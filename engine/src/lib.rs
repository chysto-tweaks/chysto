//! CHYSTO engine: a declarative tweak catalog, a planner that shows every
//! change before it is made, and a journal that can undo each one.
//!
//! The system itself is the source of truth. The state of a tweak is always
//! read from the system through [`backend::SystemBackend`]; the journal only
//! remembers what a target held before the engine changed it.

pub mod app;
pub mod apps;
pub mod backend;
pub mod catalog;
pub mod cleanup;
pub mod dns;
mod embedded;
pub mod engine;
pub mod hardware;
pub mod health;
pub mod journal;
pub mod model;
pub mod processes;
pub mod profile;
pub mod programs;
pub mod unattend;
pub mod watch;
#[cfg(windows)]
pub mod windows;
#[cfg(windows)]
pub mod winget;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("catalog: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("journal: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unknown tweak {0}")]
    UnknownTweak(String),
    #[error("unknown journal session {0}")]
    UnknownSession(u64),
    #[error("unknown program {0}")]
    UnknownApp(String),
    #[error("profile: {0}")]
    Profile(ProfileProblem),
    #[error("winget: {0}")]
    Winget(String),
    #[error("{0}")]
    Backend(String),
}

/// Why a file was not accepted as a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProfileProblem {
    #[error("this is not a CHYSTO profile")]
    NotAProfile,
    #[error("the file is too large to be a profile")]
    TooLarge,
    #[error("made by a newer CHYSTO (profile version {found}, this one reads up to {supported})")]
    Newer { found: u32, supported: u32 },
}

impl Error {
    /// A stable name for the kind of error, so an interface can show it in its own language.
    pub fn code(&self) -> &'static str {
        match self {
            Error::Io(_) => "io",
            Error::Toml(_) => "catalog",
            Error::Json(_) => "journal",
            Error::UnknownTweak(_) => "unknown_tweak",
            Error::UnknownSession(_) => "unknown_session",
            Error::UnknownApp(_) => "unknown_app",
            Error::Profile(ProfileProblem::NotAProfile) => "profile_invalid",
            Error::Profile(ProfileProblem::TooLarge) => "profile_too_large",
            Error::Profile(ProfileProblem::Newer { .. }) => "profile_newer",
            Error::Winget(_) => "winget",
            Error::Backend(_) => "backend",
        }
    }

    /// The part of the message that needs no translation: an id, or the system's own words.
    pub fn detail(&self) -> String {
        match self {
            Error::Io(error) => error.to_string(),
            Error::Toml(error) => error.to_string(),
            Error::Json(error) => error.to_string(),
            Error::UnknownTweak(id) | Error::UnknownApp(id) => id.clone(),
            Error::UnknownSession(id) => id.to_string(),
            Error::Profile(_) => String::new(),
            Error::Winget(text) | Error::Backend(text) => text.clone(),
        }
    }
}
