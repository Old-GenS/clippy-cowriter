//! Saved sources: a details file and a text file each, in the paper's folder.

use crate::{
    cite::Details,
    papers::{read, write},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, path::PathBuf};

/// How much of a source's own words we hold.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Have {
    Full,
    Summary,
    Details,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Source {
    pub key: String,
    pub have: Have,
    pub details: Details,
}

/// A search result or feed item, before anyone has saved it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Found {
    pub from: String,
    /// One line about it, for reading in a list.
    pub summary: String,
    pub have: Have,
    /// The abstract, or the part of the page the search returned.
    pub text: String,
    pub details: Details,
}

#[derive(Serialize)]
pub struct Passage {
    pub key: String,
    pub title: String,
    pub text: String,
}

/// The sources folder of one paper.
pub struct Sources {
    pub dir: PathBuf,
}

impl Sources {
    pub fn list(&self) -> Result<Vec<Source>, String> {
        let mut all = Vec::new();
        if self.dir.exists() {
            for entry in fs::read_dir(&self.dir).map_err(|e| e.to_string())? {
                let path = entry.map_err(|e| e.to_string())?.path();
                if path.extension().is_some_and(|e| e == "json") {
                    let source: Source = serde_json::from_str(&read(&path)?)
                        .map_err(|e| format!("{} can't be read: {e}", path.display()))?;
                    all.push(source);
                }
            }
        }
        all.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(all)
    }

    pub fn text(&self, key: &str) -> Result<String, String> {
        read(&self.path(key, "md")?)
    }

    pub fn save_found(&self, found: Found) -> Result<(), String> {
        let d = &found.details;
        let same = |a: &str, b: &str| !a.is_empty() && a == b;
        if self.list()?.iter().any(|s| same(&s.details.url, &d.url) || same(&s.details.doi, &d.doi)) {
            return Err("That one is already in your sources.".into());
        }
        let key = self.new_key(d)?;
        self.put(&Source { key, have: found.have, details: found.details }, Some(&found.text))
    }

    /// Adds the user's file as a new source, or as the full text of one they have.
    pub fn save_file(&self, to: Option<&str>, name: &str, bytes: &[u8], today: &str) -> Result<(), String> {
        let (title, kind) = name.rsplit_once('.').unwrap_or((name, ""));
        let kind = kind.to_lowercase();
        let text = match kind.as_str() {
            "pdf" => pdf_text(bytes)?,
            "txt" | "md" => String::from_utf8_lossy(bytes).into_owned(),
            _ => return Err("Only text, Markdown and PDF files work.".into()),
        };
        if text.trim().is_empty() {
            return Err("There's no text in that file. If it's a scan, it needs text recognition first.".into());
        }
        let source = match to {
            Some(key) => Source { have: Have::Full, ..self.get(key)? },
            None => {
                let details = Details {
                    kind: "article".into(),
                    title: title.into(),
                    accessed: today.into(),
                    ..Default::default()
                };
                Source { key: self.new_key(&details)?, have: Have::Full, details }
            }
        };
        self.put(&source, Some(&text))?;
        if kind == "pdf" {
            fs::write(self.path(&source.key, "pdf")?, bytes).map_err(|e| format!("Couldn't keep the PDF: {e}"))?;
        }
        Ok(())
    }

    pub fn edit(&self, key: &str, details: Details) -> Result<(), String> {
        self.put(&Source { details, ..self.get(key)? }, None)
    }

    pub fn remove(&self, key: &str) -> Result<(), String> {
        self.get(key)?;
        for kind in ["md", "pdf", "json"] {
            let path = self.path(key, kind)?;
            if path.exists() {
                fs::remove_file(path).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    /// Searches the text of every saved source.
    pub fn search(&self, query: &str) -> Result<Vec<Passage>, String> {
        let mut hits = Vec::new();
        for source in self.list()? {
            let text = self.text(&source.key)?;
            for (score, text) in passages(&text, query) {
                let title = source.details.title.clone();
                hits.push((score, Passage { key: source.key.clone(), title, text }));
            }
        }
        hits.sort_by_key(|h| std::cmp::Reverse(h.0));
        Ok(hits.into_iter().take(12).map(|h| h.1).collect())
    }

    fn get(&self, key: &str) -> Result<Source, String> {
        self.list()?.into_iter().find(|s| s.key == key).ok_or("That source doesn't exist.".into())
    }

    fn put(&self, source: &Source, text: Option<&str>) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        if let Some(text) = text {
            write(&self.path(&source.key, "md")?, text)?;
        }
        let json = serde_json::to_string_pretty(source).map_err(|e| e.to_string())?;
        write(&self.path(&source.key, "json")?, &json)
    }

    fn path(&self, key: &str, kind: &str) -> Result<PathBuf, String> {
        if key.is_empty() || !key.chars().all(|c| c.is_alphanumeric() || c == '-') {
            return Err("That isn't a source name.".into());
        }
        Ok(self.dir.join(format!("{key}.{kind}")))
    }

    /// Like "carson-1962": short, readable in the draft, and never reused.
    fn new_key(&self, d: &Details) -> Result<String, String> {
        let name = d.authors.first().map_or(d.title.as_str(), |a| a.family.as_str());
        let word = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let mut words: Vec<String> = name.split_whitespace().map(word).filter(|w| !w.is_empty()).take(3).collect();
        words.extend(d.date.get(..4).map(String::from));
        let base = if words.is_empty() { "source".into() } else { words.join("-") };
        let taken: HashSet<String> = self.list()?.into_iter().map(|s| s.key).collect();
        let mut key = base.clone();
        let mut n = 2;
        while taken.contains(&key) {
            key = format!("{base}-{n}");
            n += 1;
        }
        Ok(key)
    }
}

fn pdf_text(bytes: &[u8]) -> Result<String, String> {
    // The library can panic on damaged files.
    match std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes)) {
        Ok(Ok(text)) => Ok(text),
        _ => Err("That PDF couldn't be read.".into()),
    }
}

/// The parts of a text that share words with the query, best first, each with
/// how many of the query's words it has.
pub fn passages(text: &str, query: &str) -> Vec<(usize, String)> {
    let words = |t: &str| -> HashSet<String> {
        t.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2).map(str::to_lowercase).collect()
    };
    let wanted = words(query);
    let mut hits: Vec<_> = pieces(text)
        .into_iter()
        .map(|p| (words(&p).intersection(&wanted).count(), p))
        .filter(|(score, _)| *score > 0 && *score * 2 >= wanted.len())
        .collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    hits
}

/// Paragraphs, with long ones cut between words.
fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut piece = String::new();
    for line in text.lines().chain([""]) {
        if line.trim().is_empty() && !piece.is_empty() {
            out.push(std::mem::take(&mut piece));
        }
        for word in line.split_whitespace() {
            if piece.len() + word.len() > 700 {
                out.push(std::mem::take(&mut piece));
            }
            if !piece.is_empty() {
                piece.push(' ');
            }
            piece.push_str(word);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cite::Name;

    fn sources(test: &str) -> Sources {
        let dir = std::env::temp_dir().join(format!("cowriter-src-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Sources { dir }
    }

    fn found(url: &str) -> Found {
        let authors = vec![Name { family: "van Dyk".into(), given: "Jo".into() }];
        Found {
            from: "Journal".into(),
            summary: String::new(),
            have: Have::Summary,
            text: "An abstract.".into(),
            details: Details { authors, date: "2020-01-02".into(), url: url.into(), ..Default::default() },
        }
    }

    #[test]
    fn saving_keeps_text_and_details_and_skips_duplicates() {
        let s = sources("save");
        s.save_found(found("https://a.test/1")).unwrap();
        s.save_found(found("https://a.test/2")).unwrap();
        assert!(s.save_found(found("https://a.test/1")).is_err());
        let keys: Vec<_> = s.list().unwrap().into_iter().map(|s| s.key).collect();
        assert_eq!(keys, ["van-dyk-2020", "van-dyk-2020-2"]);
        assert_eq!(s.text("van-dyk-2020").unwrap(), "An abstract.");
    }

    #[test]
    fn a_file_can_become_the_full_text_of_a_saved_source() {
        let s = sources("file");
        s.save_found(found("https://a.test/1")).unwrap();
        s.save_file(Some("van-dyk-2020"), "x.txt", b"All of it.", "2026-01-01").unwrap();
        let all = s.list().unwrap();
        assert_eq!((all.len(), all[0].have, all[0].details.date.as_str()), (1, Have::Full, "2020-01-02"));
        assert_eq!(s.text("van-dyk-2020").unwrap(), "All of it.");
    }

    #[test]
    fn bad_files_and_names_are_refused() {
        let s = sources("bad");
        assert!(s.save_file(None, "a.pdf", b"not a pdf", "").is_err());
        assert!(s.save_file(None, "a.exe", b"x", "").is_err());
        assert!(s.save_file(None, "a.txt", b"  \n", "").is_err());
        assert!(s.text("../../secret").is_err());
        assert!(s.list().unwrap().is_empty());
    }

    #[test]
    fn search_finds_the_right_passage() {
        let s = sources("search");
        let text = b"Bread needs salt.\n\nThe oven should be hot before baking.\n\nCats sleep.";
        s.save_file(None, "baking.txt", text, "").unwrap();
        let hits = s.search("hot oven").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text, "The oven should be hot before baking.");
    }
}
