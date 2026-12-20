//! Installing programs from the catalog through a package manager.
//!
//! Only programs listed in the catalog can be installed, so a profile file
//! from someone else cannot make the engine install an arbitrary package.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::Error;

/// The part of a package manager the engine needs. Winget on a real system.
pub trait PackageManager {
    /// Ids of the installed packages, in lowercase.
    fn installed(&self) -> Result<HashSet<String>, Error>;
    fn install(&mut self, id: &str) -> Result<(), Error>;
}

/// What happened to one program, reported as it happens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Progress {
    Started { id: String },
    Installed { id: String },
    AlreadyInstalled { id: String },
    Failed { id: String, message: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct InstallReport {
    pub installed: Vec<String>,
    pub already_installed: Vec<String>,
    pub failed: Vec<InstallFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstallFailure {
    pub id: String,
    pub message: String,
}

/// Installs the programs one after another. A program that fails does not
/// stop the rest: they do not depend on each other.
///
/// Nothing is installed if any id is missing from the catalog.
pub fn install_all<M: PackageManager>(
    catalog: &Catalog,
    manager: &mut M,
    ids: &[String],
    mut on_progress: impl FnMut(&Progress),
) -> Result<InstallReport, Error> {
    let mut wanted: Vec<&str> = Vec::new();
    for id in ids {
        let app = catalog.app(id).ok_or_else(|| Error::UnknownApp(id.clone()))?;
        if !wanted.contains(&app.id.as_str()) {
            wanted.push(&app.id);
        }
    }

    // If the list of installed programs cannot be read, try every program:
    // the package manager itself will not install one twice.
    let present = manager.installed().unwrap_or_default();
    let mut report = InstallReport::default();
    for id in wanted {
        let id = id.to_string();
        if present.contains(&id.to_ascii_lowercase()) {
            on_progress(&Progress::AlreadyInstalled { id: id.clone() });
            report.already_installed.push(id);
            continue;
        }
        on_progress(&Progress::Started { id: id.clone() });
        match manager.install(&id) {
            Ok(()) => {
                on_progress(&Progress::Installed { id: id.clone() });
                report.installed.push(id);
            }
            Err(error) => {
                let message = error.to_string();
                on_progress(&Progress::Failed { id: id.clone(), message: message.clone() });
                report.failed.push(InstallFailure { id, message });
            }
        }
    }
    Ok(report)
}

/// Reads the package ids out of the file `winget export` writes.
pub fn parse_export(json: &str) -> Result<HashSet<String>, Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Export {
        #[serde(default)]
        sources: Vec<Source>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Source {
        #[serde(default)]
        packages: Vec<Package>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Package {
        package_identifier: String,
    }

    // Winget writes the file with a byte order mark on some versions.
    let export: Export = serde_json::from_str(json.trim_start_matches('\u{feff}'))
        .map_err(|error| Error::Winget(format!("unexpected export file: {error}")))?;
    Ok(export
        .sources
        .into_iter()
        .flat_map(|source| source.packages)
        .map(|package| package.package_identifier.to_ascii_lowercase())
        .collect())
}

/// A program the package manager can update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Upgrade {
    pub name: String,
    pub id: String,
    /// The installed version.
    pub from: String,
    /// The version it would be updated to.
    pub to: String,
}

/// Reads the table `winget upgrade` prints: a header, a rule of dashes, one
/// program a line, then an empty line. The words in the header depend on the
/// language of Windows, so rows are read from their right end: the last three
/// words are the id and the two versions, everything before them is the name.
/// A row that does not read that way is left out.
pub fn parse_upgrades(output: &str, source: &str) -> Vec<Upgrade> {
    // Winget draws a spinner with carriage returns before the table.
    let lines: Vec<&str> = output.lines().map(|line| line.rsplit('\r').next().unwrap_or(line).trim_end()).collect();
    let Some(rule) = lines.iter().position(|line| line.len() >= 10 && line.chars().all(|c| c == '-')) else {
        return Vec::new();
    };
    lines[rule + 1..]
        .iter()
        .take_while(|line| !line.trim().is_empty())
        .filter_map(|line| {
            let mut words: Vec<&str> = line.split_whitespace().collect();
            // With several sources winget adds a last column naming the source.
            if words.len() >= 5 && words.last().is_some_and(|word| word.eq_ignore_ascii_case(source)) {
                words.pop();
            }
            let to = words.pop()?;
            let from = words.pop()?;
            let id = words.pop()?;
            let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+');
            if words.is_empty() || !id.contains('.') || !id.chars().all(plain) {
                return None;
            }
            Some(Upgrade { name: words.join(" "), id: id.to_string(), from: from.to_string(), to: to.to_string() })
        })
        .collect()
}

/// A package manager that lives in memory, for tests.
#[derive(Debug, Clone, Default)]
pub struct FakePackages {
    pub present: HashSet<String>,
    /// Ids whose installation fails.
    pub broken: HashSet<String>,
    /// When set, the list of installed programs cannot be read.
    pub blind: bool,
    /// Every id `install` was called with, in order.
    pub calls: Vec<String>,
}

impl PackageManager for FakePackages {
    fn installed(&self) -> Result<HashSet<String>, Error> {
        if self.blind {
            return Err(Error::Winget("cannot list packages".to_string()));
        }
        Ok(self.present.clone())
    }

    fn install(&mut self, id: &str) -> Result<(), Error> {
        self.calls.push(id.to_string());
        if self.broken.contains(id) {
            return Err(Error::Winget(format!("{id} failed to install")));
        }
        self.present.insert(id.to_ascii_lowercase());
        Ok(())
    }
}
