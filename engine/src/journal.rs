//! The record of every write the engine made, so each one can be undone.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{Change, RestorePoint, Target, Usage, Value};
use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub tweak: String,
    /// `true` when the tweak was being turned on.
    pub on: bool,
    pub changes: Vec<Change>,
}

/// Everything one press of "Apply" wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: u64,
    /// Seconds since the Unix epoch.
    pub time: u64,
    pub reverted: bool,
    /// What became of the restore point asked for before the first write.
    #[serde(default)]
    pub restore_point: Option<RestorePoint>,
    /// What the computer was using right before the first write.
    #[serde(default)]
    pub usage_before: Option<Usage>,
    /// The same right after the last write.
    #[serde(default)]
    pub usage_after: Option<Usage>,
    /// The same after the first restart that followed: services and startup
    /// items only show their effect then.
    #[serde(default)]
    pub usage_settled: Option<Usage>,
    pub entries: Vec<Entry>,
}

/// `Journal::default()` lives in memory only; [`Journal::open`] ties it to a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    next_id: u64,
    pub sessions: Vec<Session>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl Journal {
    /// Loads the journal kept at `path`. A missing file is an empty journal.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let mut journal = match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)?,
            Err(error) if error.kind() == ErrorKind::NotFound => Journal::default(),
            Err(error) => return Err(error.into()),
        };
        journal.path = Some(path.to_path_buf());
        Ok(journal)
    }

    /// Saves to the file the journal was opened from, if any. Writes to a
    /// temporary file first, so a crash cannot leave half a journal.
    pub fn persist(&self) -> Result<(), Error> {
        let Some(path) = &self.path else { return Ok(()) };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension("tmp");
        fs::write(&temp, serde_json::to_string_pretty(self)?)?;
        fs::rename(&temp, path)?;
        Ok(())
    }

    /// Takes in what another CHYSTO wrote to the file meanwhile, such as the
    /// command line while the window sits in the tray. Saving writes the whole
    /// file, so without this those runs would be lost, and with them the way back.
    pub fn refresh(&mut self) {
        let Some(path) = &self.path else { return };
        // A file that cannot be read, or lacks a run kept only in memory, changes nothing.
        match Journal::open(path) {
            Ok(disk) if disk.next_id >= self.next_id => *self = disk,
            _ => {}
        }
    }

    pub(crate) fn take_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// What `target` held before `tweak` was last turned on, if the journal knows.
    pub fn value_before(&self, tweak: &str, target: &Target) -> Option<&Value> {
        self.sessions
            .iter()
            .rev()
            .filter(|session| !session.reverted)
            .flat_map(|session| session.entries.iter().rev())
            .filter(|entry| entry.on && entry.tweak == tweak)
            .flat_map(|entry| &entry.changes)
            .find(|change| change.target == *target)
            .map(|change| &change.before)
    }
}
