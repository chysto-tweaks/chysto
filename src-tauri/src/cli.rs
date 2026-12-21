//! CHYSTO from the command line, for scripts and for the first sign-in after
//! a clean install:
//!
//! ```text
//! CHYSTO.exe apply <file.chysto> [--apps] [--quiet]
//! CHYSTO.exe revert <session id | last>
//! CHYSTO.exe status
//! CHYSTO.exe list
//! CHYSTO.exe clean [--scheduled]
//! ```
//!
//! It writes to the console it was started from. Windows does not wait for a
//! windowed program, so from a prompt run it as `start /wait CHYSTO.exe status`
//! or pipe it (`CHYSTO.exe status | more`).
//!
//! Exit codes: 0 done, 1 something failed, 2 administrator rights needed.

use std::io::Write;

use chysto_engine::app::App;
use chysto_engine::apps::{install_all, Progress};
use chysto_engine::catalog::Catalog;
use chysto_engine::journal::Journal;
use chysto_engine::model::TweakState;
use chysto_engine::profile::MAX_BYTES;
use chysto_engine::windows::{journal_path, WindowsBackend};
use chysto_engine::winget::Winget;

use crate::elevation;

const OK: i32 = 0;
const FAILED: i32 = 1;
const NEEDS_ADMIN: i32 = 2;

/// Everything said during this run, for the log of the commands that write.
static SAID: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

macro_rules! say {
    ($($arg:tt)*) => {{
        let line = format!($($arg)*);
        let _ = writeln!(std::io::stdout(), "{line}");
        if let Ok(mut said) = SAID.lock() {
            said.push_str(&line);
            said.push('\n');
        }
    }};
}

/// Keeps what `apply` and `revert` said in `cli.log` next to the journal: at
/// the first sign-in after a clean install there is no console to read it in.
fn keep_log(args: &[String], code: i32) {
    let path = chysto_engine::windows::journal_path().with_file_name("cli.log");
    let Ok(said) = SAID.lock() else { return };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let entry = format!("--- {now} chysto {} -> exit {code}\n{}", args.join(" "), said.trim_start());
    // A log that grew past 1 MB starts over.
    let append = std::fs::metadata(&path).is_ok_and(|meta| meta.len() < 1024 * 1024);
    let mut file = std::fs::OpenOptions::new();
    file.create(true);
    if append { file.append(true) } else { file.write(true).truncate(true) };
    if let Ok(mut file) = file.open(&path) {
        let _ = file.write_all(entry.as_bytes());
    }
}

/// Runs a command if the arguments name one; `None` means open the window.
pub fn run_if_asked() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first()?.to_lowercase();
    if !matches!(command.as_str(), "apply" | "revert" | "status" | "list" | "clean" | "help" | "--help" | "/?") {
        return None;
    }
    attach_console();
    say!("");
    let rest = &args[1..];
    let code = match command.as_str() {
        "apply" => apply(rest),
        "revert" => revert(rest),
        "status" => status(),
        "list" => list(),
        "clean" => clean(),
        _ => help(),
    };
    let _ = std::io::stdout().flush();
    if matches!(command.as_str(), "apply" | "revert" | "clean") {
        keep_log(&args, code);
    }
    Some(code)
}

fn attach_console() {
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // Fails when there is no console to attach to, as at the first sign-in; output is then dropped.
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

fn help() -> i32 {
    say!("CHYSTO {}", env!("CARGO_PKG_VERSION"));
    say!("  apply <file.chysto> [--apps] [--quiet]   turn on the settings of a profile (and install its programs)");
    say!("  revert <session id | last>               roll back one run from the journal");
    say!("  status                                   what is on, and what Windows turned back");
    say!("  list                                     every setting and its state");
    say!("  clean                                    empty temporary files and caches (not the Recycle Bin or Windows.old)");
    say!("Exit codes: 0 done, 1 something failed, 2 administrator rights needed.");
    say!("CHYSTO is a window program, so a shell does not wait for it on its own:");
    say!("  PowerShell: chysto status | Out-Host        cmd: start /wait chysto status");
    OK
}

fn catalog() -> Catalog {
    Catalog::embedded().expect("the built-in catalog is valid")
}

/// The engine as it reads the system, with the journal if it can be read.
fn reading() -> App<WindowsBackend> {
    let journal = Journal::open(&journal_path()).unwrap_or_default();
    App { catalog: catalog(), backend: WindowsBackend::default(), journal, trial: true, hardware: None }
}

/// The engine that writes, or the exit code to leave with.
fn writing() -> Result<App<WindowsBackend>, i32> {
    if !elevation::is_elevated() {
        say!("This needs administrator rights. Run it from a terminal opened as administrator.");
        return Err(NEEDS_ADMIN);
    }
    if let Some((running, signed_in)) = elevation::other_account() {
        say!("{}", elevation::other_account_text(&running, &signed_in));
        return Err(FAILED);
    }
    match Journal::open(&journal_path()) {
        Ok(journal) => Ok(App { catalog: catalog(), backend: WindowsBackend::writable(), journal, trial: false, hardware: None }),
        Err(error) => {
            say!("The journal {} could not be read ({error}). Nothing was changed.", journal_path().display());
            Err(FAILED)
        }
    }
}

fn apply(args: &[String]) -> i32 {
    let quiet = args.iter().any(|arg| arg == "--quiet");
    let with_apps = args.iter().any(|arg| arg == "--apps");
    let Some(file) = args.iter().find(|arg| !arg.starts_with("--")) else {
        say!("Which profile? CHYSTO.exe apply <file.chysto>");
        return FAILED;
    };
    let text = match std::fs::metadata(file) {
        Ok(meta) if meta.len() > MAX_BYTES as u64 => Err("the file is too large to be a profile".to_string()),
        Ok(_) => std::fs::read_to_string(file).map_err(|e| e.to_string()),
        Err(error) => Err(error.to_string()),
    };
    let text = match text {
        Ok(text) => text,
        Err(error) => {
            say!("{file}: {error}");
            return FAILED;
        }
    };
    let mut app = match writing() {
        Ok(app) => app,
        Err(code) => return code,
    };
    let loaded = match app.load_profile(&text) {
        Ok(loaded) => loaded,
        Err(error) => {
            say!("{file}: {error}");
            return FAILED;
        }
    };
    say!("Profile \"{}\": {} settings, {} programs", loaded.name, loaded.tweaks.len(), loaded.apps.len());
    if !loaded.danger.is_empty() {
        say!("Not turned on from a file (risky): {}", loaded.danger.join(", "));
    }
    let unusable: Vec<&String> = loaded.unsupported.iter().chain(&loaded.unknown_tweaks).collect();
    if !unusable.is_empty() {
        say!("Not available on this Windows: {}", unusable.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
    }
    let mut code = OK;
    let mut left: Vec<String> = loaded.tweaks.clone();
    // Right after the first sign-in Windows is still writing settings of its
    // own, and a run stops when a value changes under it. The rest is planned
    // again from what the system holds now and tried once or twice more.
    for attempt in 1..=3 {
        let wanted: Vec<(String, bool)> = left.iter().map(|id| (id.clone(), true)).collect();
        let outcome = match app.apply(&wanted) {
            Ok(applied) => applied.outcome,
            Err(error) => {
                say!("Could not apply: {error}");
                return FAILED;
            }
        };
        if !quiet {
            for id in &outcome.applied {
                say!("  on  {id}");
            }
        }
        match outcome.session {
            Some(id) => say!("Turned on {} settings (journal run {id}).", outcome.applied.len()),
            None if attempt == 1 => say!("Everything was already on."),
            None => {}
        }
        let Some(failure) = outcome.failure else {
            code = OK;
            break;
        };
        say!("Stopped at {}: {} ({})", failure.tweak, failure.message, failure.target);
        code = FAILED;
        let from = left.iter().position(|id| *id == failure.tweak).unwrap_or(0);
        left.drain(..from);
        if attempt < 3 {
            say!("Trying the {} settings left again in 5 seconds.", left.len());
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    }
    if loaded.dns.is_some() || !loaded.startup_off.is_empty() {
        match app.apply_profile_extras(loaded.dns, &loaded.startup_off) {
            Ok(recorded) => match recorded.outcome.session {
                Some(id) => say!("DNS and startup items set (journal run {id})."),
                None => say!("DNS and startup items were already as in the profile."),
            },
            Err(error) => {
                say!("Could not set DNS and startup items: {error}");
                code = FAILED;
            }
        }
    }
    if with_apps && !loaded.apps.is_empty() {
        say!("Installing {} programs...", loaded.apps.len());
        let report = install_all(&app.catalog, &mut Winget, &loaded.apps, |progress| {
            if !quiet {
                match progress {
                    Progress::Installed { id } => say!("  installed  {id}"),
                    Progress::AlreadyInstalled { id } => say!("  was there  {id}"),
                    Progress::Failed { id, message } => say!("  failed     {id}: {message}"),
                    Progress::Started { .. } => {}
                }
            }
        });
        match report {
            Ok(report) => {
                say!("Programs: {} installed, {} already there, {} failed.", report.installed.len(), report.already_installed.len(), report.failed.len());
                if !report.failed.is_empty() {
                    code = FAILED;
                }
            }
            Err(error) => {
                say!("Could not install programs: {error}");
                code = FAILED;
            }
        }
    }
    code
}

fn revert(args: &[String]) -> i32 {
    let Some(which) = args.first() else {
        say!("Which run? CHYSTO.exe revert <session id | last>");
        return FAILED;
    };
    let mut app = match writing() {
        Ok(app) => app,
        Err(code) => return code,
    };
    let id = if which.eq_ignore_ascii_case("last") {
        app.journal.sessions.iter().rev().find(|session| !session.reverted).map(|session| session.id)
    } else {
        which.parse().ok()
    };
    let Some(id) = id else {
        say!("Nothing to roll back.");
        return FAILED;
    };
    match app.revert(id) {
        Ok(rolled) => {
            let reverted = rolled.reverted;
            say!("Run {id}: {} changes put back, {} left as found (changed since).", reverted.restored, reverted.skipped.len());
            for failed in &reverted.failed {
                say!("  could not put back {}: {}", failed.target, failed.message);
            }
            if reverted.failed.is_empty() { OK } else { FAILED }
        }
        Err(error) => {
            say!("Could not roll back {id}: {error}");
            FAILED
        }
    }
}

fn status() -> i32 {
    let app = reading();
    let snapshot = app.snapshot();
    let on = snapshot.tweaks.iter().filter(|view| view.state == TweakState::On).count();
    let partial = snapshot.tweaks.iter().filter(|view| view.state == TweakState::Partial).count();
    say!("CHYSTO {}  Windows build {} ({:?})", env!("CARGO_PKG_VERSION"), snapshot.build, snapshot.edition);
    say!("Settings on: {on} of {}, partly on: {partial}", snapshot.tweaks.len());
    let open = app.journal.sessions.iter().filter(|session| !session.reverted).count();
    say!("Journal: {} runs, {open} not rolled back", app.journal.sessions.len());
    if snapshot.drifted.is_empty() {
        say!("Windows has not turned anything back.");
    } else {
        say!("Windows turned back: {}", snapshot.drifted.join(", "));
    }
    OK
}

/// Empties the spots the weekly cleanup is for. It cannot be undone, so it
/// never touches the Recycle Bin or Windows.old.
fn clean() -> i32 {
    use chysto_engine::cleanup::{Cleaner, SCHEDULED};
    if !elevation::is_elevated() {
        say!("This needs administrator rights. Run it from a terminal opened as administrator.");
        return NEEDS_ADMIN;
    }
    let cleaned = chysto_engine::windows::WindowsCleaner.clean(&SCHEDULED);
    let freed: u64 = cleaned.iter().map(|spot| spot.freed).sum();
    let mut code = OK;
    for spot in &cleaned {
        match &spot.error {
            Some(error) => {
                say!("  {:?}: {error}", spot.spot);
                code = FAILED;
            }
            None => say!("  {:?}: {} MB, {} files left in use", spot.spot, spot.freed / (1024 * 1024), spot.skipped),
        }
    }
    say!("Freed {} MB.", freed / (1024 * 1024));
    code
}

fn list() -> i32 {
    let snapshot = reading().snapshot();
    for view in &snapshot.tweaks {
        let state = match view.state {
            TweakState::On => "on     ",
            TweakState::Off => "off    ",
            TweakState::Partial => "partial",
        };
        say!("{state} {:<32} {}", view.tweak.id, view.tweak.title.en);
    }
    OK
}