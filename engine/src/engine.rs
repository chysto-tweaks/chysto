//! detect → plan → apply → verify, and rollback from the journal.
//!
//! [`plan`] is the dry run: it reads the system and returns the exact writes
//! that [`apply`] would make, without making any.

use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::backend::SystemBackend;
use crate::catalog::Catalog;
use crate::journal::{Entry, Journal, Session};
use crate::model::{Change, RestorePoint, Reversibility, Target, Tweak, TweakState, Unavailable};
use crate::Error;

/// Reads the current state of one tweak from the system.
pub fn detect(tweak: &Tweak, backend: &impl SystemBackend) -> Result<TweakState, Error> {
    let mut on = 0;
    for action in &tweak.actions {
        if action.is_on(&backend.read(&action.target())?) {
            on += 1;
        }
    }
    Ok(match on {
        0 => TweakState::Off,
        n if n == tweak.actions.len() => TweakState::On,
        _ => TweakState::Partial,
    })
}

/// Whether this system can hold everything the tweak would write. A power
/// plan the computer does not offer is the case in point.
pub fn offered(tweak: &Tweak, backend: &impl SystemBackend) -> bool {
    tweak.actions.iter().all(|action| backend.offers(&action.target(), &action.on_value()))
}

/// Why the tweak cannot be turned on here, if it cannot.
pub fn unavailable(tweak: &Tweak, backend: &impl SystemBackend) -> Option<Unavailable> {
    if !tweak.supports_build(backend.windows_build()) {
        Some(Unavailable::Build)
    } else if !tweak.supports_edition(backend.edition()) {
        Some(Unavailable::Edition)
    } else if !offered(tweak, backend) {
        Some(Unavailable::Computer)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    pub tweak: String,
    /// `true` turns the tweak on, `false` turns it off.
    pub on: bool,
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// Tweaks left out because this Windows build, edition or computer does not support them.
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub changes: usize,
    /// Tweaks being turned on, counted by how they can be undone.
    pub reversible: usize,
    pub reinstallable: usize,
    pub irreversible: usize,
    pub reboot: bool,
}

impl Plan {
    pub fn summary(&self, catalog: &Catalog) -> Summary {
        let mut summary = Summary::default();
        for step in &self.steps {
            summary.changes += step.changes.len();
            let Some(tweak) = catalog.get(&step.tweak) else { continue };
            summary.reboot |= tweak.reboot;
            if step.on {
                match tweak.reversibility {
                    Reversibility::Reversible => summary.reversible += 1,
                    Reversibility::Reinstallable => summary.reinstallable += 1,
                    Reversibility::Irreversible => summary.irreversible += 1,
                }
            }
        }
        summary
    }
}

/// Works out the writes needed to bring each wanted tweak to the wanted state.
///
/// Targets already in that state produce no change. Turning a tweak off puts
/// back what the journal saw before the tweak was turned on, and falls back to
/// the Windows default from the catalog when the journal has nothing.
pub fn plan(
    catalog: &Catalog,
    backend: &impl SystemBackend,
    journal: &Journal,
    wanted: &[(&str, bool)],
) -> Result<Plan, Error> {
    let mut plan = Plan::default();
    for &(id, on) in wanted {
        let tweak = catalog.get(id).ok_or_else(|| Error::UnknownTweak(id.to_string()))?;
        if plan.steps.iter().any(|step| step.tweak == id) || plan.skipped.iter().any(|s| s == id) {
            continue;
        }
        if on && unavailable(tweak, backend).is_some() {
            plan.skipped.push(id.to_string());
            continue;
        }
        let mut changes = Vec::new();
        // Turning off walks the actions backwards, so a value is removed
        // before the key that holds it.
        let actions: Vec<_> = if on { tweak.actions.iter().collect() } else { tweak.actions.iter().rev().collect() };
        for action in actions {
            let target = action.target();
            let before = backend.read(&target)?;
            let is_on = action.is_on(&before);
            let after = if on {
                if is_on {
                    continue;
                }
                action.on_value()
            } else {
                // A missing service or task counts as on, but there is nothing to put back.
                if !is_on || before.is_missing() {
                    continue;
                }
                journal.value_before(id, &target).cloned().unwrap_or_else(|| action.off_value())
            };
            if after != before {
                changes.push(Change { target, before, after });
            }
        }
        if !changes.is_empty() {
            plan.steps.push(Step { tweak: id.to_string(), on, changes });
        }
    }
    Ok(plan)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Failure {
    pub tweak: String,
    pub target: Target,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Outcome {
    /// The journal session that recorded the writes, if any were made.
    pub session: Option<u64>,
    /// What became of the restore point asked for before the first write.
    pub restore_point: Option<RestorePoint>,
    pub applied: Vec<String>,
    /// The first tweak that could not be applied. Its own writes were undone
    /// and the tweaks after it were not started.
    pub failure: Option<Failure>,
}

/// Makes the writes of a plan, one tweak at a time.
///
/// Each tweak is written to the journal before the system is touched, so a
/// crash leaves a record to roll back from. Every write is read back. If a
/// write fails, that tweak's earlier writes are undone and the run stops;
/// tweaks applied before it stay applied and stay in the journal.
pub fn apply(plan: &Plan, backend: &mut impl SystemBackend, journal: &mut Journal) -> Result<Outcome, Error> {
    let mut outcome = Outcome::default();
    if plan.steps.is_empty() {
        return Ok(outcome);
    }
    let id = journal.take_id();
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let index = journal.sessions.len();
    let restore_point = backend.restore_point();
    outcome.restore_point = Some(restore_point.clone());
    journal.sessions.push(Session { id, time, reverted: false, restore_point: Some(restore_point), usage_before: None, usage_after: None, usage_settled: None, entries: Vec::new() });

    for step in &plan.steps {
        journal.sessions[index].entries.push(Entry {
            tweak: step.tweak.clone(),
            on: step.on,
            changes: step.changes.clone(),
        });
        journal.persist()?;

        if let Some((failed_at, message)) = write_step(step, backend) {
            // Undo only what this run wrote. The change that failed is left as
            // found: if it holds a value we did not write, it is not ours to reset.
            for change in step.changes[..failed_at].iter().rev() {
                if backend.read(&change.target).is_ok_and(|current| current == change.after) {
                    let _ = backend.write(&change.target, &change.before);
                }
            }
            journal.sessions[index].entries.pop();
            outcome.failure = Some(Failure {
                tweak: step.tweak.clone(),
                target: step.changes[failed_at].target.clone(),
                message,
            });
            break;
        }
        outcome.applied.push(step.tweak.clone());
    }

    if journal.sessions[index].entries.is_empty() {
        journal.sessions.pop();
    } else {
        outcome.session = Some(id);
    }
    journal.persist()?;
    Ok(outcome)
}

/// Returns the index of the change that failed and why, or `None` on success.
fn write_step(step: &Step, backend: &mut impl SystemBackend) -> Option<(usize, String)> {
    for (index, change) in step.changes.iter().enumerate() {
        let result = (|| -> Result<(), String> {
            let current = backend.read(&change.target).map_err(|e| e.to_string())?;
            if current != change.before {
                return Err("the system changed after the plan was made".to_string());
            }
            backend.write(&change.target, &change.after).map_err(|e| e.to_string())?;
            let written = backend.read(&change.target).map_err(|e| e.to_string())?;
            if written != change.after {
                return Err("the value did not stick".to_string());
            }
            Ok(())
        })();
        if let Err(message) = result {
            return Some((index, message));
        }
    }
    None
}

/// A change that could not be put back, with what the system said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NotRestored {
    pub target: Target,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Reverted {
    pub restored: usize,
    /// Targets that no longer hold what the session wrote. They were changed
    /// by something else since, so they are left alone.
    pub skipped: Vec<Target>,
    /// Changes the system refused to take back, such as an app that has to
    /// come from the Microsoft Store while the PC is offline. The session
    /// stays open, so it can be undone again later.
    pub failed: Vec<NotRestored>,
}

/// Undoes one journal session, newest write first. A change that cannot be put
/// back does not stop the rest: it is listed in `failed`.
///
/// To undo a single tweak instead, plan it with `(id, false)` and apply.
pub fn revert_session(id: u64, backend: &mut impl SystemBackend, journal: &mut Journal) -> Result<Reverted, Error> {
    let index = journal.sessions.iter().position(|s| s.id == id).ok_or(Error::UnknownSession(id))?;
    let mut reverted = Reverted::default();
    if journal.sessions[index].reverted {
        return Ok(reverted);
    }
    let changes: Vec<Change> =
        journal.sessions[index].entries.iter().rev().flat_map(|entry| entry.changes.iter().rev()).cloned().collect();
    for change in changes {
        let undone = backend.read(&change.target).and_then(|current| {
            if current == change.after {
                backend.write(&change.target, &change.before).map(|()| Some(true))
            } else {
                Ok((current != change.before).then_some(false))
            }
        });
        match undone {
            Ok(Some(true)) => reverted.restored += 1,
            Ok(Some(false)) => reverted.skipped.push(change.target),
            Ok(None) => {}
            Err(error) => reverted.failed.push(NotRestored { target: change.target, message: error.to_string() }),
        }
    }
    journal.sessions[index].reverted = reverted.failed.is_empty();
    journal.persist()?;
    Ok(reverted)
}

/// Undoes every session that has not been undone yet, newest first.
pub fn revert_all(backend: &mut impl SystemBackend, journal: &mut Journal) -> Result<Reverted, Error> {
    let ids: Vec<u64> = journal.sessions.iter().rev().filter(|s| !s.reverted).map(|s| s.id).collect();
    let mut total = Reverted::default();
    for id in ids {
        let reverted = revert_session(id, backend, journal)?;
        total.restored += reverted.restored;
        total.skipped.extend(reverted.skipped);
        total.failed.extend(reverted.failed);
    }
    Ok(total)
}
