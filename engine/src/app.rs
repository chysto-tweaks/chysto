//! What the interface talks to: the catalog, the system and the journal in
//! one place, with answers shaped for display.

use serde::Serialize;

use crate::backend::SystemBackend;
use crate::catalog::Catalog;
use crate::engine::{self, Outcome, Plan, Reverted, Summary};
use crate::journal::{Journal, Session};
use crate::hardware::{recommend, Hardware, Recommendation};
use crate::model::{AppEntry, Edition, Guide, Preset, Protection, Tweak, TweakState, Unavailable, Usage};
use crate::profile::{Loaded, Profile};
use crate::Error;

pub struct App<B> {
    pub catalog: Catalog,
    pub backend: B,
    pub journal: Journal,
    /// `true` when writes do not reach the real system.
    pub trial: bool,
    /// What the computer is made of, when it could be read.
    pub hardware: Option<Hardware>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TweakView {
    #[serde(flatten)]
    pub tweak: Tweak,
    pub state: TweakState,
    /// `false` when this Windows build is outside the tweak's range, or the
    /// computer does not offer what the tweak would set.
    pub supported: bool,
    /// Why it cannot be turned on here, when `supported` is `false`.
    pub unavailable: Option<Unavailable>,
    /// Why the state could not be read, if it could not.
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub build: u32,
    pub edition: Edition,
    /// Whether Windows can make a restore point before the first write.
    pub protection: Protection,
    pub trial: bool,
    pub hardware: Option<Hardware>,
    /// The preset that suits this hardware, if the catalog has it.
    pub recommended: Option<Recommendation>,
    pub tweaks: Vec<TweakView>,
    pub presets: Vec<Preset>,
    /// Programs that can be installed. Whether each one is installed is asked
    /// separately, because the package manager takes seconds to answer.
    pub apps: Vec<AppEntry>,
    pub guides: Vec<Guide>,
    /// Newest first.
    pub journal: Vec<Session>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preview {
    pub plan: Plan,
    pub summary: Summary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Applied {
    pub outcome: Outcome,
    pub snapshot: Snapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RolledBack {
    pub reverted: Reverted,
    pub snapshot: Snapshot,
}

/// How long Windows has to be up before a measurement after a restart counts.
pub const SETTLE_SECS: u64 = 180;

fn as_refs(wanted: &[(String, bool)]) -> Vec<(&str, bool)> {
    wanted.iter().map(|(id, on)| (id.as_str(), *on)).collect()
}

impl<B: SystemBackend> App<B> {
    /// The state of every tweak, read from the system right now.
    pub fn snapshot(&self) -> Snapshot {
        let build = self.backend.windows_build();
        let tweaks = self
            .catalog
            .tweaks
            .iter()
            .map(|tweak| {
                let (state, error) = match engine::detect(tweak, &self.backend) {
                    Ok(state) => (state, None),
                    Err(error) => (TweakState::Off, Some(error.to_string())),
                };
                let unavailable = engine::unavailable(tweak, &self.backend);
                TweakView { tweak: tweak.clone(), state, supported: unavailable.is_none(), unavailable, error }
            })
            .collect();
        let recommended = self
            .hardware
            .as_ref()
            .map(recommend)
            .filter(|pick| self.catalog.presets.iter().any(|preset| preset.id == pick.preset));
        Snapshot {
            build,
            edition: self.backend.edition(),
            protection: self.backend.protection(),
            trial: self.trial,
            hardware: self.hardware.clone(),
            recommended,
            tweaks,
            presets: self.catalog.presets.clone(),
            apps: self.catalog.apps.clone(),
            guides: self.catalog.guides.clone(),
            journal: self.journal.sessions.iter().rev().cloned().collect(),
        }
    }

    /// The dry run: what applying `wanted` would write.
    pub fn preview(&self, wanted: &[(String, bool)]) -> Result<Preview, Error> {
        let plan = engine::plan(&self.catalog, &self.backend, &self.journal, &as_refs(wanted))?;
        let summary = plan.summary(&self.catalog);
        Ok(Preview { plan, summary })
    }

    /// Plans from the current state of the system and applies at once, so the
    /// plan can never be stale.
    pub fn apply(&mut self, wanted: &[(String, bool)]) -> Result<Applied, Error> {
        let plan = engine::plan(&self.catalog, &self.backend, &self.journal, &as_refs(wanted))?;
        // A trial run changes nothing, so there is nothing to measure.
        let before = if self.trial { None } else { self.backend.usage() };
        let outcome = engine::apply(&plan, &mut self.backend, &mut self.journal)?;
        if let (Some(before), Some(id)) = (before, outcome.session) {
            let after = self.backend.usage();
            if let Some(session) = self.journal.sessions.iter_mut().find(|session| session.id == id) {
                session.usage_before = Some(before);
                session.usage_after = after;
            }
            self.journal.persist()?;
        }
        Ok(Applied { outcome, snapshot: self.snapshot() })
    }

    /// What the computer is using right now.
    pub fn usage(&self) -> Option<Usage> {
        self.backend.usage()
    }

    /// Measures again for the runs that Windows has been restarted after, once
    /// it has been up for [`SETTLE_SECS`]: right after a start the numbers are
    /// still moving. `now` and `uptime` are in seconds. Says whether the journal changed.
    pub fn settle_usage(&mut self, now: u64, uptime: u64) -> Result<bool, Error> {
        if uptime < SETTLE_SECS {
            return Ok(false);
        }
        let started = now.saturating_sub(uptime);
        let waiting = |session: &Session| {
            !session.reverted && session.usage_before.is_some() && session.usage_settled.is_none() && session.time < started
        };
        if !self.journal.sessions.iter().any(waiting) {
            return Ok(false);
        }
        let Some(usage) = self.backend.usage() else { return Ok(false) };
        for session in self.journal.sessions.iter_mut().filter(|session| waiting(session)) {
            session.usage_settled = Some(usage);
        }
        self.journal.persist()?;
        Ok(true)
    }

    pub fn revert(&mut self, session: u64) -> Result<RolledBack, Error> {
        let reverted = engine::revert_session(session, &mut self.backend, &mut self.journal)?;
        Ok(RolledBack { reverted, snapshot: self.snapshot() })
    }

    /// A profile of the given tweaks and programs, ready to be written to a file.
    pub fn profile(&self, name: &str, tweaks: &[String], apps: &[String]) -> Result<Profile, Error> {
        Profile::new(&self.catalog, name, tweaks, apps)
    }

    /// Reads a profile file and sorts it into what this system can use.
    pub fn load_profile(&self, text: &str) -> Result<Loaded, Error> {
        Ok(Profile::from_json(text)?.resolve(&self.catalog, self.backend.windows_build(), self.backend.edition()))
    }
}
