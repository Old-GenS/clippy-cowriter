//! Finding sources: OpenAlex for papers, and the results of a web search.

use crate::{
    cite::{Details, Name},
    keys::{Keys, Service},
    openrouter::{Page, explain},
    sources::{Found, Have},
};
use serde_json::Value;
use std::{collections::HashMap, time::Duration};

pub struct OpenAlex {
    http: reqwest::Client,
    base: String,
    keys: Keys,
}

impl OpenAlex {
    pub fn new(base: &str, keys: Keys) -> Self {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).build().expect("HTTP client");
        OpenAlex { http, base: base.into(), keys }
    }

    /// Papers about `query`, most relevant first. `since` is YYYY-MM-DD.
    pub async fn search(&self, query: &str, since: Option<&str>) -> Result<Vec<Found>, String> {
        let mut params = vec![
            ("search", query.to_string()),
            // Puts the closest of the top 100 first.
            ("rerank", "true".into()),
            ("per_page", "10".into()),
            (
                "select",
                "doi,display_name,publication_date,type,authorships,primary_location,biblio,abstract_inverted_index"
                    .into(),
            ),
        ];
        if let Some(since) = since {
            params.push(("filter", format!("from_publication_date:{since}")));
        }
        let key = self.keys.get(Service::OpenAlex)?;
        if !key.is_empty() {
            params.push(("api_key", key));
        }
        let url = format!("{}/works", self.base);
        let failed = |e| format!("Paper search failed: {}", explain(&e));
        let response = self.http.get(url).query(&params).send().await.map_err(failed)?;
        if response.status().as_u16() == 429 {
            return Err("Paper search has used up OpenAlex's free allowance for now. It resets daily.".into());
        }
        let body: Value = response.error_for_status().map_err(failed)?.json().await.map_err(failed)?;
        Ok(body["results"].as_array().into_iter().flatten().filter_map(paper).collect())
    }
}

fn paper(work: &Value) -> Option<Found> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let title = plain(work["display_name"].as_str()?);
    let place = &work["primary_location"];
    let doi = text(&work["doi"]).trim_start_matches("https://doi.org/").to_string();
    let url = match doi.is_empty() {
        true => text(&place["landing_page_url"]),
        false => format!("https://doi.org/{doi}"),
    };
    if url.is_empty() {
        return None;
    }
    let names = work["authorships"].as_array().into_iter().flatten();
    let biblio = &work["biblio"];
    let (first, last) = (text(&biblio["first_page"]), text(&biblio["last_page"]));
    let details = Details {
        kind: match work["type"].as_str() {
            Some("book") => "book",
            Some("report" | "dissertation") => "report",
            _ => "article",
        }
        .into(),
        title,
        authors: names.filter_map(|a| a["author"]["display_name"].as_str()).map(Name::parse).collect(),
        date: text(&work["publication_date"]),
        container: text(&place["source"]["display_name"]),
        publisher: text(&place["source"]["host_organization_name"]),
        volume: text(&biblio["volume"]),
        issue: text(&biblio["issue"]),
        pages: if first == last || last.is_empty() { first } else { format!("{first}-{last}") },
        doi,
        url,
        accessed: String::new(),
    };
    let summary = plain(&abstract_text(&work["abstract_inverted_index"]));
    let from = [&details.container, &details.publisher].into_iter().find(|s| !s.is_empty());
    Some(Found {
        from: from.cloned().unwrap_or("OpenAlex".into()),
        summary: first_sentence(&summary),
        have: if summary.is_empty() { Have::Details } else { Have::Summary },
        text: summary,
        details,
    })
}

/// OpenAlex stores abstracts as each word with its positions.
fn abstract_text(index: &Value) -> String {
    let mut words: Vec<(u64, &str)> = index
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(word, places)| places.as_array().into_iter().flatten().filter_map(move |p| Some((p.as_u64()?, word.as_str()))))
        .collect();
    words.sort_unstable();
    words.into_iter().map(|w| w.1).collect::<Vec<_>>().join(" ")
}

/// Takes out tags such as <i>, which turn up in titles. A lone "<" is kept.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let tag = rest.len() > 1 && (rest.as_bytes()[1].is_ascii_alphabetic() || rest.as_bytes()[1] == b'/');
        match rest.find('>') {
            Some(end) if tag => rest = &rest[end + 1..],
            _ => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("&amp;", "&").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn first_sentence(text: &str) -> String {
    let end = text.match_indices(". ").map(|m| m.0 + 1).find(|end| *end >= 40).unwrap_or(text.len());
    shorten(&text[..end], 240)
}

fn shorten(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.into(),
    }
}

/// Joins the search engine's pages with the lines the model wrote about them.
/// Pages come only from the engine. From the model we take a summary, and a date
/// if the page itself shows it, so a made-up link or date can't get through.
pub fn web_results(pages: Vec<Page>, reply: &str) -> Vec<Found> {
    let mut lines: HashMap<String, Value> = HashMap::new();
    for line in reply.lines() {
        if let Ok(value) = serde_json::from_str::<Value>(line.trim().trim_end_matches(','))
            && let Some(url) = value["url"].as_str()
        {
            lines.insert(url.into(), value);
        }
    }
    let web = |url: &str| url.starts_with("https://") || url.starts_with("http://");
    pages
        .into_iter()
        .filter(|p| web(&p.url))
        .map(|page| {
            let line = lines.get(&page.url).unwrap_or(&Value::Null);
            let date = line["date"].as_str().filter(|d| shows_date(&page, d)).unwrap_or("");
            let summary = line["summary"].as_str().map_or_else(|| first_sentence(&plain(&page.text)), |s| shorten(s, 240));
            let host = page.url.split('/').nth(2).unwrap_or("").trim_start_matches("www.").to_string();
            let title = plain(&page.title);
            let (title, site) = split_site(&title, &host);
            Found {
                summary,
                have: if page.text.trim().is_empty() { Have::Details } else { Have::Summary },
                details: Details {
                    kind: "web".into(),
                    title: if title.is_empty() { page.url.clone() } else { title.into() },
                    date: date.into(),
                    container: site.unwrap_or(&host).into(),
                    url: page.url,
                    ..Default::default()
                },
                from: host,
                text: page.text,
            }
        })
        .collect()
}

/// Web titles often end in the site's name: "Story | News | The Site". After a
/// bar it always is. After a dash it could be part of the title, so there it has
/// to look like the address.
fn split_site<'a>(title: &'a str, host: &str) -> (&'a str, Option<&'a str>) {
    if let Some((story, rest)) = title.split_once(" | ")
        && !story.trim().is_empty()
    {
        return (story.trim(), rest.rsplit(" | ").next().map(str::trim).filter(|s| !s.is_empty()));
    }
    let letters = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    for dash in [" - ", " – ", " — "] {
        if let Some((story, site)) = title.rsplit_once(dash) {
            let name = letters(site);
            if name.len() > 2 && letters(host).contains(&name) {
                return (story.trim(), Some(site.trim()));
            }
        }
    }
    (title, None)
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// Whether the page has this YYYY-MM-DD date somewhere, in words or numbers.
fn shows_date(page: &Page, date: &str) -> bool {
    let parts: Vec<&str> = date.split('-').collect();
    let [year, month, day] = parts[..] else { return false };
    let (Ok(m), Ok(d)) = (month.parse::<usize>(), day.parse::<usize>()) else { return false };
    if date.len() != 10 || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return false;
    }
    let text = format!("{} {}", page.url, page.text).to_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let is_day = |w: &str| w.trim_end_matches(['s', 't', 'n', 'd', 'r', 'h']).parse() == Ok(d);
    let is_month = |w: &str| w.parse() == Ok(m) || w.starts_with(MONTHS[m - 1]);
    // The three parts side by side, in any order.
    words.windows(3).any(|w| w.contains(&year) && w.iter().any(|w| is_month(w)) && w.iter().any(|w| is_day(w)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page(url: &str, text: &str) -> Page {
        Page { url: url.into(), title: "A <b>title</b>".into(), text: text.into() }
    }

    #[test]
    fn links_and_dates_the_search_did_not_return_are_dropped() {
        let pages = vec![page("https://www.a.test/x", "Posted Dec. 18, 2026. Text."), page("https://b.test/y", "No date here.")];
        let reply = r#"{"url":"https://www.a.test/x","date":"2026-12-18","summary":"About x."}
{"url":"https://b.test/y","date":"2026-12-01","summary":"About y."}
{"url":"https://invented.test/","date":null,"summary":"Never existed."}"#;
        let found = web_results(pages, reply);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].details.date.as_str(), found[0].from.as_str()), ("2026-12-18", "a.test"));
        assert_eq!(found[0].details.title, "A title");
        assert_eq!((found[1].details.date.as_str(), found[1].summary.as_str()), ("", "About y."));
    }

    #[test]
    fn site_names_come_off_titles_but_real_dashes_stay() {
        for (title, host, story, site) in [
            ("Story | News | The Site", "x.test", "Story", Some("The Site")),
            ("A day - and a night | The Site", "x.test", "A day - and a night", Some("The Site")),
            ("Story - Daily Bugle", "dailybugle.com", "Story", Some("Daily Bugle")),
            ("Peace – at last", "x.test", "Peace – at last", None),
            ("Plain title", "x.test", "Plain title", None),
        ] {
            assert_eq!(split_site(title, host), (story, site));
        }
    }

    #[test]
    fn a_useless_reply_still_leaves_the_results() {
        let found = web_results(vec![page("https://a.test/", "Some text."), page("javascript:alert(1)", "")], "Sorry!");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].summary, "Some text.");
    }

    #[test]
    fn dates_are_recognised_in_common_forms() {
        for text in ["18 December 2026", "December 18th, 2026", "2026-12-18", "12/18/2026"] {
            assert!(shows_date(&page("", text), "2026-12-18"), "{text}");
        }
        assert!(shows_date(&page("https://a.test/2026/12/18/story", ""), "2026-12-18"));
        for text in ["2026", "18 November 2026", "17 December 2026", "December 2026 drew 18 people"] {
            assert!(!shows_date(&page("", text), "2026-12-18"), "{text}");
        }
    }

    #[test]
    fn a_paper_becomes_a_source() {
        let found = paper(&json!({
            "display_name": "Effects of <i>X</i>", "doi": "https://doi.org/10.1/x", "publication_date": "2011-08-02", "type": "article",
            "authorships": [{"author": {"display_name": "Frank van Langevelde"}}],
            "primary_location": {"source": {"display_name": "A Journal"}},
            "biblio": {"volume": "1", "issue": null, "first_page": "5", "last_page": "9"},
            "abstract_inverted_index": {"again": [2], "Words": [0], "and": [1]},
        }))
        .unwrap();
        assert_eq!((found.details.title.as_str(), found.text.as_str()), ("Effects of X", "Words and again"));
        assert_eq!((found.details.pages.as_str(), found.details.authors[0].family.as_str()), ("5-9", "van Langevelde"));
        assert!(found.have == Have::Summary);
    }
}
