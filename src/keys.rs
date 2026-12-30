//! API keys. One typed in the app is kept in the user's own settings folder,
//! outside the project, and wins over an environment variable. Read before every
//! use, so a new key works straight away. Keys are never sent to the page.

use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    OpenRouter,
    OpenAlex,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    openrouter: String,
    openalex: String,
}

impl Saved {
    fn slot(&mut self, service: Service) -> &mut String {
        match service {
            Service::OpenRouter => &mut self.openrouter,
            Service::OpenAlex => &mut self.openalex,
        }
    }
}

#[derive(Clone)]
pub struct Keys {
    /// None when the system doesn't say where settings go.
    file: Option<PathBuf>,
    openrouter: String,
    openalex: String,
}

impl Keys {
    pub fn new() -> Keys {
        let var = |name: &str| env::var(name).unwrap_or_default().trim().to_string();
        let file = settings_folder().map(|d| d.join("clippy-cowriter").join("keys.json"));
        Keys { file, openrouter: var("OPENROUTER_API_KEY"), openalex: var("OPENALEX_API_KEY") }
    }

    /// Empty when there's no key.
    pub fn get(&self, service: Service) -> Result<String, String> {
        let typed = std::mem::take(self.read()?.slot(service));
        Ok(if typed.is_empty() { self.from_environment(service).into() } else { typed })
    }

    /// Where a key comes from: "app", "environment" or "missing".
    pub fn status(&self, service: Service) -> Result<&'static str, String> {
        Ok(match (self.read()?.slot(service).is_empty(), self.from_environment(service).is_empty()) {
            (false, _) => "app",
            (true, false) => "environment",
            (true, true) => "missing",
        })
    }

    /// An empty key removes the saved one.
    pub fn set(&self, service: Service, key: &str) -> Result<(), String> {
        let key = key.trim();
        if key.len() > 500 || !key.chars().all(|c| c.is_ascii_graphic()) {
            return Err("That doesn't look like a key. Copy it again, with nothing before or after it.".into());
        }
        let mut saved = self.read()?;
        *saved.slot(service) = key.into();
        let file = self.file.as_ref().ok_or("There's no settings folder to save keys in.")?;
        let json = serde_json::to_string_pretty(&saved).map_err(|e| e.to_string())?;
        write_private(file, &json).map_err(|e| format!("Couldn't save the key: {e}"))
    }

    fn from_environment(&self, service: Service) -> &str {
        match service {
            Service::OpenRouter => &self.openrouter,
            Service::OpenAlex => &self.openalex,
        }
    }

    fn read(&self) -> Result<Saved, String> {
        let Some(file) = &self.file else { return Ok(Saved::default()) };
        match fs::read_to_string(file) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|_| format!("The keys file is damaged. Delete it and add your keys again: {}", file.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Saved::default()),
            Err(e) => Err(format!("Couldn't read the keys file: {e}")),
        }
    }

    #[cfg(test)]
    pub fn fixed(key: &str) -> Keys {
        Keys { file: None, openrouter: key.into(), openalex: key.into() }
    }
}

fn settings_folder() -> Option<PathBuf> {
    let folder = |name: &str| env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        folder("APPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        folder("XDG_CONFIG_HOME").or_else(|| folder("HOME").map(|h| h.join(".config")))
    }
}

/// Only the user can read the file, from the moment it exists. On Windows the
/// folder already sees to that.
fn write_private(file: &PathBuf, text: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let temp = file.with_extension("tmp");
    if temp.exists() {
        fs::remove_file(&temp)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&temp)?.write_all(text.as_bytes())?;
    fs::rename(&temp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_key_wins_and_can_be_removed() {
        let dir = env::temp_dir().join(format!("cowriter-keys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join("keys.json");
        let keys = Keys { file: Some(file.clone()), ..Keys::fixed("from-env") };
        let status = || keys.status(Service::OpenRouter).unwrap();
        assert_eq!(status(), "environment");
        keys.set(Service::OpenRouter, "  typed\n").unwrap();
        assert_eq!((status(), keys.get(Service::OpenRouter).unwrap().as_str()), ("app", "typed"));
        assert_eq!(keys.get(Service::OpenAlex).unwrap(), "from-env");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert!(keys.set(Service::OpenRouter, "two words").is_err());
        assert_eq!(keys.get(Service::OpenRouter).unwrap(), "typed");
        keys.set(Service::OpenRouter, "").unwrap();
        assert_eq!(status(), "environment");
    }
}
