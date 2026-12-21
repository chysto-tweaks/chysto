//! A profile: the tweaks that are on and the programs to install, in one
//! `.chysto` file that moves to the next Windows installation.
//!
//! A profile may come from someone else, so loading one never turns on a
//! danger tweak and never names a program outside the catalog.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::dns::DnsChoice;
use crate::model::{Edition, Risk};
use crate::{Error, ProfileProblem};

pub const FORMAT: &str = "chysto-profile";
pub const VERSION: u32 = 1;
/// A profile is a short list of ids. Anything larger is not a profile.
pub const MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub format: String,
    pub version: u32,
    pub name: String,
    /// Seconds since the Unix epoch.
    pub created: u64,
    /// Ids of the tweaks that were on.
    pub tweaks: Vec<String>,
    /// Winget ids of the programs.
    pub apps: Vec<String>,
    /// The DNS servers to set; absent in profiles of CHYSTO 0.1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dns: Option<ProfileDns>,
    /// Names of the startup items to switch off, where this computer has them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub startup_off: Vec<String>,
}

/// The DNS a profile carries: one of the offered choices, never an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileDns {
    pub choice: DnsChoice,
    pub encrypted: bool,
}

/// A profile sorted against the catalog and this Windows build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Loaded {
    pub name: String,
    pub created: u64,
    /// Tweaks that can be turned on here.
    pub tweaks: Vec<String>,
    /// Danger tweaks: listed, never turned on from a file.
    pub danger: Vec<String>,
    /// Tweaks this build or edition of Windows does not support.
    pub unsupported: Vec<String>,
    /// Ids this version of the catalog does not know.
    pub unknown_tweaks: Vec<String>,
    pub apps: Vec<String>,
    pub unknown_apps: Vec<String>,
    pub dns: Option<ProfileDns>,
    pub startup_off: Vec<String>,
}

impl Profile {
    /// Builds a profile from ids, all of which must be in the catalog.
    pub fn new(catalog: &Catalog, name: &str, tweaks: &[String], apps: &[String]) -> Result<Self, Error> {
        let mut profile = Profile {
            format: FORMAT.to_string(),
            version: VERSION,
            name: name.trim().to_string(),
            created: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            tweaks: Vec::new(),
            apps: Vec::new(),
            dns: None,
            startup_off: Vec::new(),
        };
        // Catalog order, so two profiles with the same content are the same file.
        for tweak in &catalog.tweaks {
            if tweaks.contains(&tweak.id) {
                profile.tweaks.push(tweak.id.clone());
            }
        }
        if let Some(unknown) = tweaks.iter().find(|id| catalog.get(id).is_none()) {
            return Err(Error::UnknownTweak(unknown.clone()));
        }
        for app in &catalog.apps {
            if apps.iter().any(|id| id.eq_ignore_ascii_case(&app.id)) {
                profile.apps.push(app.id.clone());
            }
        }
        if let Some(unknown) = apps.iter().find(|id| catalog.app(id).is_none()) {
            return Err(Error::UnknownApp(unknown.clone()));
        }
        Ok(profile)
    }

    pub fn to_json(&self) -> Result<String, Error> {
        Ok(serde_json::to_string_pretty(self)? + "\n")
    }

    pub fn from_json(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(Error::Profile(ProfileProblem::TooLarge));
        }
        let profile: Profile = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|_| Error::Profile(ProfileProblem::NotAProfile))?;
        if profile.format != FORMAT {
            return Err(Error::Profile(ProfileProblem::NotAProfile));
        }
        if profile.version > VERSION {
            return Err(Error::Profile(ProfileProblem::Newer { found: profile.version, supported: VERSION }));
        }
        Ok(profile)
    }

    /// Sorts the ids into what can be used on this system and what cannot.
    pub fn resolve(&self, catalog: &Catalog, build: u32, edition: Edition) -> Loaded {
        let mut loaded = Loaded {
            name: self.name.clone(),
            created: self.created,
            tweaks: Vec::new(),
            danger: Vec::new(),
            unsupported: Vec::new(),
            unknown_tweaks: Vec::new(),
            apps: Vec::new(),
            unknown_apps: Vec::new(),
            dns: self.dns,
            // A file from someone else may hold anything: only names of a sane length.
            startup_off: self.startup_off.iter().filter(|name| !name.trim().is_empty() && name.len() <= 260).take(200).cloned().collect(),
        };
        for id in &self.tweaks {
            let list = match catalog.get(id) {
                None => &mut loaded.unknown_tweaks,
                Some(tweak) if tweak.risk == Risk::Danger => &mut loaded.danger,
                Some(tweak) if !tweak.supports_build(build) || !tweak.supports_edition(edition) => &mut loaded.unsupported,
                Some(_) => &mut loaded.tweaks,
            };
            if !list.contains(id) {
                list.push(id.clone());
            }
        }
        for id in &self.apps {
            match catalog.app(id) {
                Some(app) if !loaded.apps.contains(&app.id) => loaded.apps.push(app.id.clone()),
                Some(_) => {}
                None if !loaded.unknown_apps.contains(id) => loaded.unknown_apps.push(id.clone()),
                None => {}
            }
        }
        loaded
    }
}
