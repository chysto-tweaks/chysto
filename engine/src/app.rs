//! What the interface talks to: the catalog, the system and the journal in
//! one place, with answers shaped for display.

use serde::Serialize;

use crate::backend::SystemBackend;
use crate::catalog::Catalog;
use crate::dns::DnsChoice;
use crate::engine::{self, Outcome, Plan, Reverted, Step, Summary};
use crate::journal::{Journal, Session};
use crate::hardware::{recommend, Hardware, Recommendation};
use crate::model::{
    AppEntry, Change, Edition, Family, Guide, Hive, NetInterface, Preset, Protection, StartupItem, StartupList, Target,
    Tweak, TweakState, Unavailable, Usage, Value,
};
use crate::profile::{Loaded, Profile};
use crate::watch;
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
    /// Tweaks the journal says are on that Windows has turned back.
    pub drifted: Vec<String>,
}

/// A startup item and whether it may run at sign-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StartupView {
    #[serde(flatten)]
    pub item: StartupItem,
    pub enabled: bool,
}

/// An adapter's DNS servers, family by family, and which offered choice they are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DnsView {
    pub interface: NetInterface,
    pub servers: Vec<(Family, Option<Vec<String>>)>,
    /// `None` when the servers were set by hand to something else.
    pub choice: Option<DnsChoice>,
}

/// What a switch outside the catalog wrote, and the journal after it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recorded {
    pub outcome: Outcome,
    /// Newest first.
    pub journal: Vec<Session>,
}

/// The journal id of a startup item's switch.
pub fn startup_entry(name: &str) -> String {
    format!("startup:{name}")
}

/// The journal id of a change of DNS servers.
pub const DNS_ENTRY: &str = "dns";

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
        let tweaks: Vec<TweakView> = self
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
        let expected = watch::expected_on(&self.journal);
        let drifted = tweaks
            .iter()
            .filter(|view| expected.contains(&view.tweak.id))
            .filter(|view| view.supported && view.error.is_none() && view.state != TweakState::On)
            .map(|view| view.tweak.id.clone())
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
            drifted,
        }
    }

    /// The startup items and whether each may run.
    pub fn startup(&self) -> Result<Vec<StartupView>, Error> {
        self.backend
            .startup_items()
            .into_iter()
            .map(|item| {
                let enabled = self.backend.read(&item.target())? == Value::Startup(true);
                Ok(StartupView { item, enabled })
            })
            .collect()
    }

    /// Lets a startup item run at sign-in or keeps it from running. Only an
    /// item the system lists can be switched, and the switch goes into the
    /// journal like any tweak.
    pub fn set_startup(&mut self, hive: Hive, list: StartupList, name: &str, enabled: bool) -> Result<Recorded, Error> {
        let item = self
            .backend
            .startup_items()
            .into_iter()
            .find(|item| item.hive == hive && item.list == list && item.name == name)
            .ok_or_else(|| Error::Backend(format!("there is no startup item {name}")))?;
        let target = item.target();
        let before = self.backend.read(&target)?;
        let after = Value::Startup(enabled);
        let steps = if before == after {
            Vec::new()
        } else {
            vec![Step { tweak: startup_entry(name), on: !enabled, changes: vec![Change { target, before, after }] }]
        };
        self.record(steps)
    }

    /// The DNS servers of every connected adapter.
    pub fn dns(&self) -> Result<Vec<DnsView>, Error> {
        self.backend
            .interfaces()
            .into_iter()
            .map(|interface| {
                let servers = interface
                    .families
                    .iter()
                    .map(|family| {
                        let target = Target::Dns { interface: interface.id.clone(), family: *family };
                        match self.backend.read(&target)? {
                            Value::Dns(servers) => Ok((*family, servers)),
                            other => Err(Error::Backend(format!("{target} read as {other:?}"))),
                        }
                    })
                    .collect::<Result<Vec<_>, Error>>()?;
                let choice = DnsChoice::recognise(&servers);
                Ok(DnsView { interface, servers, choice })
            })
            .collect()
    }

    /// Gives every connected adapter the chosen servers, as one journal run.
    pub fn set_dns(&mut self, choice: DnsChoice) -> Result<Recorded, Error> {
        let mut changes = Vec::new();
        for view in self.dns()? {
            for (family, before) in view.servers {
                let after = choice.servers(family);
                if before != after {
                    let target = Target::Dns { interface: view.interface.id.clone(), family };
                    changes.push(Change { target, before: Value::Dns(before), after: Value::Dns(after) });
                }
            }
        }
        let steps = if changes.is_empty() {
            Vec::new()
        } else {
            vec![Step { tweak: DNS_ENTRY.to_string(), on: choice != DnsChoice::Automatic, changes }]
        };
        self.record(steps)
    }

    /// Writes steps that do not come from the catalog through the same
    /// journal as tweaks, so they roll back the same way.
    fn record(&mut self, steps: Vec<Step>) -> Result<Recorded, Error> {
        let plan = Plan { steps, skipped: Vec::new() };
        let outcome = engine::apply(&plan, &mut self.backend, &mut self.journal)?;
        Ok(Recorded { outcome, journal: self.journal.sessions.iter().rev().cloned().collect() })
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
