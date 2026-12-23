//! The few choices the user makes about CHYSTO itself, kept in
//! `%LOCALAPPDATA%\Chysto\settings.json`.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// The language of what CHYSTO says outside its window: the tray icon's menu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lang {
    Uk,
    #[default]
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Ask GitHub for a newer version at every start.
    pub check_updates: bool,
    /// Closing the window leaves CHYSTO in the tray.
    pub tray: bool,
    /// The window's language, which the tray icon follows.
    pub lang: Lang,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { check_updates: true, tray: false, lang: Lang::default() }
    }
}

fn path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|root| PathBuf::from(root).join("Chysto").join("settings.json"))
}

fn parse(text: &str) -> Settings {
    serde_json::from_str(text).unwrap_or_default()
}

/// The saved settings, or the defaults when there are none or they cannot be read.
pub fn load() -> Settings {
    path().and_then(|path| std::fs::read_to_string(path).ok()).map_or_else(Settings::default, |text| parse(&text))
}

/// Changes some of the settings and keeps the rest as they were saved.
pub fn change(edit: impl FnOnce(&mut Settings)) -> std::io::Result<()> {
    // Two switches flipped at once must not write over each other.
    static WRITING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = WRITING.lock();
    let before = load();
    let mut settings = before;
    edit(&mut settings);
    if settings == before {
        return Ok(());
    }
    let path = path().ok_or_else(|| std::io::Error::other("LOCALAPPDATA is not set"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(&settings)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_from_an_older_version_keeps_its_choice_and_gets_the_new_defaults() {
        let old = parse(r#"{ "check_updates": false }"#);
        assert_eq!(old, Settings { check_updates: false, tray: false, lang: Lang::En });
        assert_eq!(parse("not json"), Settings::default());
        let saved = Settings { check_updates: false, tray: true, lang: Lang::Uk };
        assert_eq!(parse(&serde_json::to_string(&saved).unwrap()), saved);
    }
}
