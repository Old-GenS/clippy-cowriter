//! Which model does which job. Read from models.json before every call, so a
//! change there applies straight away.

use serde::Deserialize;
use std::{fs, io, path::Path};

const BUILT_IN: &str = include_str!("../models.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub brainstorm: Job,
    pub draft: Job,
    /// Reads web search results for the feed and web search.
    #[serde(default = "built_in_search")]
    pub search: Job,
}

/// For a models.json from before this job existed.
fn built_in_search() -> Job {
    serde_json::from_str::<Settings>(BUILT_IN).expect("models.json is valid").search
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    /// The model's id on OpenRouter.
    pub model: String,
    pub thinking: Thinking,
    /// Longest reply allowed, thinking included.
    pub max_tokens: u32,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Thinking {
    None,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Thinking {
    pub fn effort(self) -> &'static str {
        match self {
            Thinking::None => "none",
            Thinking::Minimal => "minimal",
            Thinking::Low => "low",
            Thinking::Medium => "medium",
            Thinking::High => "high",
            Thinking::Xhigh => "xhigh",
            Thinking::Max => "max",
        }
    }
}

/// Uses the settings the app was built with when there's no file.
pub fn load(path: &Path) -> Result<Settings, String> {
    let text = match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => BUILT_IN.into(),
        other => other.map_err(|e| format!("Couldn't read {}: {e}", path.display()))?,
    };
    serde_json::from_str(&text).map_err(|e| format!("Not sent. There's a mistake in {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_settings_load_and_mistakes_are_explained() {
        assert!(load(Path::new("no-such-file.json")).is_ok());
        let path = std::env::temp_dir().join(format!("cowriter-settings-{}.json", std::process::id()));
        fs::write(&path, BUILT_IN.replacen("\"low\"", "\"lots\"", 1)).unwrap();
        let error = load(&path).err().unwrap();
        assert!(error.contains("lots") && error.contains("medium"), "{error}");
    }
}
