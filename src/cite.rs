//! Turns saved details into citations. Code does all of it, using the published
//! style files, so a reference can only contain what was saved.

use hayagriva::{
    BibliographyDriver, BibliographyRequest, CitationItem, CitationRequest, ElemChild, ElemChildren,
    archive::{ArchivedStyle, locales},
    citationberg::{FontStyle, LocaleCode, Style, json as csl_json, taxonomy::Locator},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// What each choice is called in the app and in the style archive.
pub const STYLES: [(&str, &str); 4] = [
    ("apa", "apa"),
    ("mla", "modern-language-association"),
    ("chicago", "chicago-author-date"),
    ("chicago-notes", "chicago-notes"),
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Details {
    /// article, book, web or report
    pub kind: String,
    pub title: String,
    pub authors: Vec<Name>,
    /// YYYY, YYYY-MM or YYYY-MM-DD
    pub date: String,
    /// The journal, site or book it appeared in.
    pub container: String,
    pub publisher: String,
    pub volume: String,
    pub issue: String,
    pub pages: String,
    pub doi: String,
    pub url: String,
    /// When it was saved, as YYYY-MM-DD.
    pub accessed: String,
}

/// An organisation has only a family name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Name {
    pub family: String,
    pub given: String,
}

impl Name {
    /// "Ada King", "King, Ada" and "Vincent van Gogh" all come out right. Other
    /// multi-word family names can't be told apart, so the user can correct them.
    pub fn parse(name: &str) -> Name {
        let name = name.trim();
        if let Some((family, given)) = name.split_once(',') {
            return Name { family: family.trim().into(), given: given.trim().into() };
        }
        let words: Vec<&str> = name.split_whitespace().collect();
        let mut start = words.len().saturating_sub(1);
        while start > 1 && words[start - 1].chars().all(char::is_lowercase) {
            start -= 1;
        }
        Name { family: words[start..].join(" "), given: words[..start].join(" ") }
    }
}

fn date_parts(date: &str) -> Option<Value> {
    let parts: Option<Vec<i32>> = date.split('-').map(|p| p.parse().ok()).collect();
    parts.filter(|p| (1..=3).contains(&p.len())).map(|p| json!({"date-parts": [p]}))
}

fn to_csl(key: &str, d: &Details) -> csl_json::Item {
    let mut item = Map::new();
    item.insert("id".into(), key.into());
    let kind = match d.kind.as_str() {
        "article" => "article-journal",
        "book" => "book",
        "report" => "report",
        _ => "webpage",
    };
    item.insert("type".into(), kind.into());
    for (field, value) in [
        ("title", &d.title),
        ("container-title", &d.container),
        ("publisher", &d.publisher),
        ("volume", &d.volume),
        ("issue", &d.issue),
        ("page", &d.pages),
        ("DOI", &d.doi),
        ("URL", &d.url),
    ] {
        if !value.is_empty() {
            item.insert(field.into(), value.as_str().into());
        }
    }
    if !d.authors.is_empty() {
        let names = d.authors.iter().map(|n| match n.given.is_empty() {
            true => json!({"literal": n.family}),
            false => json!({"family": n.family, "given": n.given}),
        });
        item.insert("author".into(), names.collect());
    }
    if let Some(date) = date_parts(&d.date) {
        item.insert("issued".into(), date);
    }
    if kind == "webpage"
        && let Some(date) = date_parts(&d.accessed)
    {
        item.insert("accessed".into(), date);
    }
    serde_json::from_value(Value::Object(item)).expect("fields match CSL-JSON")
}

/// One `[@key]` or `[@key, p. 12; @other]` in the draft.
struct Marker {
    start: usize,
    end: usize,
    items: Vec<(String, String)>,
}

fn markers(text: &str) -> Vec<Marker> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = text[from..].find("[@").map(|i| i + from) {
        let Some(end) = text[start..].find(']').map(|i| i + start + 1) else { break };
        let items = text[start + 1..end - 1].split(';').filter_map(|part| {
            let part = part.trim().strip_prefix('@')?;
            let (key, place) = part.split_once(',').unwrap_or((part, ""));
            let place = place.trim().trim_start_matches("pp.").trim_start_matches("p.").trim();
            Some((key.trim().to_string(), place.to_string()))
        });
        found.push(Marker { start, end, items: items.collect() });
        from = end;
    }
    found
}

/// The draft with its markers turned into citations and a reference list added.
/// Markers that match no source stay visible, and are returned as well.
pub fn finish(draft: &str, sources: &BTreeMap<String, Details>, style: &str) -> Result<(String, Vec<String>), String> {
    let archived = STYLES.iter().find(|s| s.0 == style).and_then(|s| ArchivedStyle::by_name(s.1));
    let Some(Style::Independent(csl)) = archived.map(|s| s.get()) else {
        return Err("Unknown citation style.".into());
    };
    let locales = locales();
    let english = Some(LocaleCode("en-US".into()));
    let items: BTreeMap<&String, csl_json::Item> = sources.iter().map(|(k, d)| (k, to_csl(k, d))).collect();

    let markers = markers(draft);
    let mut missing = BTreeSet::new();
    let mut driver = BibliographyDriver::new();
    let mut cited = Vec::new();
    for marker in &markers {
        let unknown: Vec<_> = marker.items.iter().filter(|(k, _)| !items.contains_key(k)).collect();
        missing.extend(unknown.iter().map(|(k, _)| k.clone()));
        if !unknown.is_empty() || marker.items.is_empty() {
            continue;
        }
        cited.push(marker);
        let wanted = marker.items.iter().map(|(key, place)| {
            let place = (!place.is_empty())
                .then(|| hayagriva::SpecificLocator(Locator::Page, hayagriva::LocatorPayload::Str(place)));
            CitationItem::with_locator(&items[key], place)
        });
        let note = Some(cited.len());
        driver.citation(CitationRequest::new(wanted.collect(), &csl, english.clone(), &locales, note));
    }
    if cited.is_empty() {
        return Ok((draft.to_string(), missing.into_iter().collect()));
    }
    let rendered = driver.finish(BibliographyRequest::new(&csl, english, &locales));

    let notes = style == "chicago-notes";
    let mut text = String::new();
    let mut footnotes = String::new();
    let mut from = 0;
    for (n, (marker, citation)) in cited.iter().zip(&rendered.citations).enumerate() {
        text.push_str(&draft[from..marker.start]);
        let citation = markdown(&citation.citation);
        if notes {
            text.truncate(text.trim_end_matches(' ').len());
            text.push_str(&format!("[^{}]", n + 1));
            footnotes.push_str(&format!("[^{}]: {citation}\n", n + 1));
        } else {
            text.push_str(&citation);
        }
        from = marker.end;
    }
    text.push_str(&draft[from..]);
    let heading = match style {
        "mla" => "Works Cited",
        "chicago-notes" => "Bibliography",
        _ => "References",
    };
    text = format!("{}\n\n## {heading}\n", text.trim_end());
    for item in rendered.bibliography.iter().flat_map(|b| &b.items) {
        text.push_str(&format!("\n{}\n", markdown(&item.content)));
    }
    if notes {
        text.push_str(&format!("\n{footnotes}"));
    }
    Ok((text, missing.into_iter().collect()))
}

fn markdown(children: &ElemChildren) -> String {
    let mut out = String::new();
    for child in &children.0 {
        match child {
            ElemChild::Text(t) | ElemChild::Link { text: t, .. } => {
                if t.formatting.font_style == FontStyle::Italic && !t.text.trim().is_empty() {
                    // Markdown needs the stars tight against the words.
                    let inner = t.text.trim();
                    let at = t.text.find(inner).unwrap_or(0);
                    out.push_str(&format!("{}*{inner}*{}", &t.text[..at], &t.text[at + inner.len()..]));
                } else {
                    out.push_str(&t.text);
                }
            }
            ElemChild::Elem(e) => out.push_str(&markdown(&e.children)),
            ElemChild::Markup(m) => out.push_str(m),
            ElemChild::Transparent { .. } => {}
        }
    }
    out.replace("**", "")
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAFT: &str = "One [@article, p. 440]. Two [@book]. Three [@web; @book, pp. 5-6]. Bad [@nope].";

    fn samples() -> BTreeMap<String, Details> {
        let name = |family: &str, given: &str| Name { family: family.into(), given: given.into() };
        let article = Details {
            kind: "article".into(),
            title: "Deep learning".into(),
            authors: vec![name("LeCun", "Yann"), name("Bengio", "Yoshua"), name("Hinton", "Geoffrey")],
            date: "2015-05-27".into(),
            container: "Nature".into(),
            volume: "521".into(),
            issue: "7553".into(),
            pages: "436-444".into(),
            doi: "10.1038/nature14539".into(),
            ..Default::default()
        };
        let book = Details {
            kind: "book".into(),
            title: "Silent Spring".into(),
            authors: vec![name("Carson", "Rachel")],
            date: "1962".into(),
            publisher: "Houghton Mifflin".into(),
            ..Default::default()
        };
        let web = Details {
            kind: "web".into(),
            title: "Climate change".into(),
            authors: vec![name("World Health Organization", "")],
            date: "2023-10-12".into(),
            container: "WHO News".into(),
            url: "https://www.who.int/climate".into(),
            accessed: "2026-12-30".into(),
            ..Default::default()
        };
        [("article", article), ("book", book), ("web", web)].map(|(k, d)| (k.to_string(), d)).into()
    }

    fn check(style: &str, expected: &[&str]) {
        let (text, missing) = finish(DRAFT, &samples(), style).unwrap();
        for line in expected {
            assert!(text.contains(line), "{style} should contain:\n{line}\nbut is:\n{text}");
        }
        assert_eq!(missing, ["nope"]);
        assert!(text.contains("Bad [@nope]."));
    }

    #[test]
    fn apa() {
        check("apa", &[
            "One (LeCun et al., 2015, p. 440). Two (Carson, 1962). Three (Carson, 1962, pp. 5–6; World Health Organization, 2023).",
            "\nCarson, R. (1962). *Silent Spring*. Houghton Mifflin.\n",
            "\nLeCun, Y., Bengio, Y., & Hinton, G. (2015). Deep learning. *Nature*, *521*(7553), 436–444. https://doi.org/10.1038/nature14539\n",
            "\nWorld Health Organization. (2023, October 12). *Climate change*. WHO News. https://www.who.int/climate\n",
        ]);
    }

    #[test]
    fn mla() {
        check("mla", &[
            "One (LeCun et al. 440). Two (Carson).",
            "\nCarson, Rachel. *Silent Spring*. Houghton Mifflin, 1962.\n",
            "\nLeCun, Yann, et al. “Deep Learning.” *Nature*, vol. 521, no. 7553, May 2015, pp. 436–44, https://doi.org/10.1038/nature14539.\n",
            "\nWorld Health Organization. “Climate Change.” *WHO News*, 12 Oct. 2023, https://www.who.int/climate.\n",
        ]);
    }

    #[test]
    fn chicago_author_date() {
        check("chicago", &[
            "One (LeCun et al. 2015, 440). Two (Carson 1962).",
            "\nCarson, Rachel. 1962. *Silent Spring*. Houghton Mifflin.\n",
            "\nLeCun, Yann, Yoshua Bengio, and Geoffrey Hinton. 2015. “Deep Learning.” *Nature* 521 (7553): 436–44.",
            "\nWorld Health Organization. 2023. “Climate Change.” WHO News, October 12. https://www.who.int/climate.\n",
        ]);
    }

    #[test]
    fn chicago_notes() {
        check("chicago-notes", &[
            "One[^1]. Two[^2]. Three[^3].",
            "[^1]: Yann LeCun et al., “Deep Learning,” *Nature* 521, no. 7553 (2015): 440,",
            "[^2]: Rachel Carson, *Silent Spring* (Houghton Mifflin, 1962).",
            "Carson, *Silent Spring*, 5–6.",
            "\nCarson, Rachel. *Silent Spring*. Houghton Mifflin, 1962.\n",
        ]);
    }

    #[test]
    fn names_split_the_right_way() {
        for (text, family, given) in [
            ("Ada King", "King", "Ada"),
            ("King, Ada", "King", "Ada"),
            ("Frank van Langevelde", "van Langevelde", "Frank"),
            ("Plato", "Plato", ""),
        ] {
            assert_eq!(Name::parse(text), Name { family: family.into(), given: given.into() });
        }
    }

    #[test]
    fn a_draft_without_markers_is_left_alone() {
        let draft = "Plain [link](x) and [@ unfinished";
        assert_eq!(finish(draft, &samples(), "apa").unwrap(), (draft.to_string(), vec![]));
    }
}
