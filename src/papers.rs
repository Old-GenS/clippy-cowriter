//! One folder per paper, in plain files.

use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    /// "chat" or "section"
    pub kind: String,
    pub text: String,
    /// Set when the reply was cut off or failed partway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Serialize)]
pub struct Paper {
    pub brief: String,
    pub notes: String,
    pub draft: String,
    pub chat: Vec<Message>,
}

pub struct Papers {
    pub root: PathBuf,
}

impl Papers {
    /// The folder for a paper. Names are limited so they can't leave `root`.
    pub fn dir(&self, name: &str) -> Result<PathBuf, String> {
        let ok = !name.is_empty()
            && name.len() <= 80
            && name.trim() == name
            && name.chars().all(|c| c.is_alphanumeric() || " -_".contains(c));
        if !ok {
            return Err("Use letters, numbers, spaces, - and _ in the name (80 at most).".into());
        }
        Ok(self.root.join(name))
    }

    pub fn list(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        if self.root.exists() {
            for entry in fs::read_dir(&self.root)? {
                let entry = entry?;
                if entry.file_type()?.is_dir()
                    && let Ok(name) = entry.file_name().into_string()
                    && self.dir(&name).is_ok()
                {
                    names.push(name);
                }
            }
        }
        names.sort();
        Ok(names)
    }

    pub fn create(&self, name: &str) -> Result<(), String> {
        let dir = self.dir(name)?;
        fs::create_dir_all(&self.root).map_err(|e| e.to_string())?;
        fs::create_dir(&dir).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => "There's already a paper with that name.".into(),
            _ => e.to_string(),
        })
    }

    pub fn load(&self, name: &str) -> Result<Paper, String> {
        let dir = self.dir(name)?;
        if !dir.is_dir() {
            return Err("That paper doesn't exist.".into());
        }
        let chat = read(&dir.join("chat.json"))?;
        Ok(Paper {
            brief: read(&dir.join("brief.md"))?,
            notes: read(&dir.join("notes.md"))?,
            draft: read(&dir.join("draft.md"))?,
            chat: if chat.is_empty() {
                Vec::new()
            } else {
                serde_json::from_str(&chat).map_err(|e| format!("chat.json can't be read: {e}"))?
            },
        })
    }

    /// Saves what the user typed. `was` is the text the page started from, so a
    /// second tab or another editor can't be overwritten without anyone noticing.
    pub fn save(&self, name: &str, file: &str, was: &str, text: &str) -> Result<(), String> {
        if !["brief", "notes", "draft"].contains(&file) {
            return Err("Unknown file.".into());
        }
        let path = self.dir(name)?.join(format!("{file}.md"));
        if read(&path)? != was {
            return Err(format!(
                "{file}.md was changed somewhere else. Copy anything you need from here, then reload."
            ));
        }
        write(&path, text)
    }

    pub fn add_chat(&self, name: &str, new: Vec<Message>) -> Result<Vec<Message>, String> {
        let mut chat = self.load(name)?.chat;
        chat.extend(new);
        let json = serde_json::to_string_pretty(&chat).map_err(|e| e.to_string())?;
        write(&self.dir(name)?.join("chat.json"), &json)?;
        Ok(chat)
    }
}

pub fn read(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other.map_err(|e| format!("Couldn't read {}: {e}", path.display())),
    }
}

/// Writes beside the file and swaps it in, so a crash can't leave half a draft.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    let temp = path.with_extension("tmp");
    fs::write(&temp, text)
        .and_then(|_| fs::rename(&temp, path))
        .map_err(|e| format!("Couldn't save {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn papers(test: &str) -> Papers {
        let root = std::env::temp_dir().join(format!("cowriter-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Papers { root }
    }

    #[test]
    fn typed_text_survives_reopening() {
        let p = papers("reopen");
        p.create("My paper").unwrap();
        p.save("My paper", "draft", "", "Héllo\n").unwrap();
        assert_eq!(p.load("My paper").unwrap().draft, "Héllo\n");
        assert_eq!(p.list().unwrap(), ["My paper"]);
    }

    #[test]
    fn a_stale_page_cannot_overwrite_newer_text() {
        let p = papers("stale");
        p.create("a").unwrap();
        p.save("a", "draft", "", "one").unwrap();
        assert!(p.save("a", "draft", "", "two").is_err());
        assert_eq!(p.load("a").unwrap().draft, "one");
    }

    #[test]
    fn names_cannot_leave_the_papers_folder() {
        let p = papers("names");
        for bad in ["", "..", "../x", "a/b", "a\\b", ".hidden", " a", "C:"] {
            assert!(p.create(bad).is_err(), "{bad:?}");
        }
    }
}
