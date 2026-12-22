//! The programs installed on this computer, as Windows lists them under
//! "Installed apps": the entries programs register to uninstall themselves.
//!
//! Removing one runs the program's own uninstaller. That cannot be undone and
//! goes into no journal; what the uninstaller leaves behind is left alone.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::Hive;

/// Where an entry is registered: per user, per machine, or 32-bit per machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Root {
    User,
    Machine,
    Machine32,
}

impl Root {
    pub const ALL: [Root; 3] = [Root::User, Root::Machine, Root::Machine32];

    pub fn hive(self) -> Hive {
        if self == Root::User { Hive::Hkcu } else { Hive::Hklm }
    }

    pub fn key(self) -> &'static str {
        match self {
            Root::User => r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            Root::Machine => r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            Root::Machine32 => r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        }
    }
}

/// One registered uninstall entry with the values that matter here.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub key: String,
    /// String values by name; a DWORD is given as its decimal text.
    pub values: HashMap<String, String>,
}

/// A program the user can remove.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstalledProgram {
    pub root: Root,
    /// The subkey under the root's Uninstall key.
    pub key: String,
    pub name: String,
    pub publisher: Option<String>,
    pub version: Option<String>,
    /// What the program says it takes, in kilobytes.
    pub size_kb: Option<u64>,
}

/// The key CHYSTO registers itself under; it is removed from its own window.
pub const OWN_KEY: &str = "Chysto";

/// The entries a person would recognise as programs: with a name and an
/// uninstaller Windows allows, not a part of Windows, not an update to another program, and
/// not CHYSTO itself. Sorted by name; the same program registered twice shows once.
pub fn listed(entries: impl IntoIterator<Item = (Root, Entry)>) -> Vec<InstalledProgram> {
    let mut programs: Vec<InstalledProgram> = Vec::new();
    for (root, entry) in entries {
        let value = |name: &str| entry.values.get(name).map(|v| v.trim()).filter(|v| !v.is_empty());
        let Some(name) = value("DisplayName") else { continue };
        if value("UninstallString").is_none() && value("QuietUninstallString").is_none() {
            continue;
        }
        if value("SystemComponent") == Some("1") || value("ParentKeyName").is_some() {
            continue;
        }
        // Windows marks what it will not let go, such as Edge outside Europe: its
        // uninstaller only runs, removes nothing and makes the user wait.
        if value("NoRemove") == Some("1") {
            continue;
        }
        if value("ReleaseType").is_some_and(|kind| kind.contains("Update") || kind.contains("Hotfix")) {
            continue;
        }
        // The per-user install, and the MSI one, which registers under a GUID.
        if entry.key.eq_ignore_ascii_case(OWN_KEY) || name.eq_ignore_ascii_case("CHYSTO") {
            continue;
        }
        let program = InstalledProgram {
            root,
            key: entry.key.clone(),
            name: name.to_string(),
            publisher: value("Publisher").map(str::to_string),
            version: value("DisplayVersion").map(str::to_string),
            size_kb: value("EstimatedSize").and_then(|size| size.parse().ok()),
        };
        let twin = programs.iter().any(|other| other.name == program.name && other.version == program.version);
        if !twin {
            programs.push(program);
        }
    }
    programs.sort_by_key(|program| program.name.to_lowercase());
    programs
}

/// The command to run for an entry: the quiet one when there is one. An MSI
/// entry often registers `/I`, which opens the installer's repair screen;
/// `/X` is what removes the product.
pub fn uninstall_command(entry: &Entry) -> Option<String> {
    let pick = |name: &str| entry.values.get(name).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let command = pick("QuietUninstallString").or_else(|| pick("UninstallString"))?;
    let lower = command.to_lowercase();
    if lower.starts_with("msiexec") {
        if let Some(at) = lower.find("/i{") {
            let mut fixed = command.clone();
            fixed.replace_range(at..at + 2, "/X");
            return Some(fixed);
        }
    }
    Some(command)
}
