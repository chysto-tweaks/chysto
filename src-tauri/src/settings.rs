//! The few choices the user makes about CHYSTO itself, kept in
//! `%LOCALAPPDATA%\Chysto\settings.json`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Ask GitHub for a newer version at every start.
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { check_updates: true }
    }
}

fn path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|root| PathBuf::from(root).join("Chysto").join("settings.json"))
}

/// The saved settings, or the defaults when there are none or they cannot be read.
pub fn load() -> Settings {
    path().and_then(|path| std::fs::read_to_string(path).ok()).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub fn save(settings: &Settings) -> std::io::Result<()> {
    let path = path().ok_or_else(|| std::io::Error::other("LOCALAPPDATA is not set"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(settings)?)
}