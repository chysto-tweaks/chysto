//! What is running on the computer, by program, and ending what a person asks to end.
//!
//! Ending a program changes nothing in Windows and goes into no journal, but
//! what was not saved in it is lost. So the rules here are careful: a part of
//! Windows is never ended, a process is named by its id **and** its start time
//! (Windows hands an id out again), and nothing is called hung or left over on
//! one sign alone.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::app::StartupView;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{end, holders, icon, largest, look, restart_explorer, silent};

/// A process left over does nothing for this long while being watched.
const IDLE_MS: u64 = 60_000;
/// Anything younger may still be starting something.
const YOUNG_MS: u64 = 10 * 60_000;
/// Two looks further apart than this say nothing about the load right now.
const GAP_MS: u64 = 10_000;

/// Parts of Windows that run as the user. Only a file under the Windows folder
/// counts: a program elsewhere does not become untouchable by taking the name.
const WINDOWS_PARTS: &[&str] = &[
    "applicationframehost.exe",
    "audiodg.exe",
    "consent.exe",
    "csrss.exe",
    "ctfmon.exe",
    "dllhost.exe",
    "dwm.exe",
    "fontdrvhost.exe",
    "lockapp.exe",
    "logonui.exe",
    "lsaiso.exe",
    "lsass.exe",
    "runtimebroker.exe",
    "searchhost.exe",
    "securityhealthsystray.exe",
    "services.exe",
    "shellexperiencehost.exe",
    "shellhost.exe",
    "sihost.exe",
    "smss.exe",
    "startmenuexperiencehost.exe",
    "svchost.exe",
    "taskhostw.exe",
    "textinputhost.exe",
    "userinit.exe",
    "useroobebroker.exe",
    "wininit.exe",
    "winlogon.exe",
];

const WEB_VIEW: &str = "msedgewebview2.exe";

/// Programs that only run something else: a startup command that begins with
/// one says nothing about who is running now.
const RUNNERS: &[&str] = &["cmd.exe", "conhost.exe", "cscript.exe", "powershell.exe", "pwsh.exe", "rundll32.exe", "wscript.exe"];

/// One process as Windows reports it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Raw {
    pub pid: u32,
    /// The process that started it; its id may belong to another one by now.
    pub parent: u32,
    /// The program's file name.
    pub name: String,
    /// `None` when Windows does not let it be read.
    pub path: Option<String>,
    /// The Windows session; services run in session 0.
    pub session: u32,
    /// Milliseconds since the Unix epoch; 0 when Windows does not say.
    pub started: u64,
    /// Processor time used so far, in units of 100 ns.
    pub cpu: u64,
    /// Bytes of memory only this process uses.
    pub ram: u64,
    /// Windows stops with a blue screen when it ends.
    pub critical: bool,
    /// It has a top-level window, hidden ones included.
    pub window: bool,
    /// It has a window on screen.
    pub visible: bool,
    /// A window on screen has not answered for five seconds.
    pub silent: bool,
}

/// Everything running at one moment.
#[derive(Debug, Clone, Default)]
pub struct Look {
    /// Milliseconds since the Unix epoch.
    pub at: u64,
    /// CHYSTO's own process and the session it runs in.
    pub own: u32,
    pub session: u32,
    /// The Windows folder, such as `C:\Windows`.
    pub windows: String,
    /// Processor time of all cores together so far, and the part spent working, in units of 100 ns.
    pub cpu_all: u64,
    pub cpu_busy: u64,
    pub processes: Vec<Raw>,
}

/// What a program file says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub name: Option<String>,
    pub publisher: Option<String>,
}

/// What may be done to a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// It can be closed or ended.
    App,
    /// The taskbar and the folders: it can be restarted.
    Explorer,
    /// A part of Windows, a service, another user's program or CHYSTO itself.
    System,
}

/// Names a process for good: ids alone are used again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProcessId {
    pub pid: u32,
    pub started: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProcessView {
    #[serde(flatten)]
    pub id: ProcessId,
    pub ram: u64,
    /// Share of the whole processor since the last look; `None` on the first one.
    pub cpu_pct: Option<f64>,
    pub hung: bool,
    pub leftover: bool,
}

/// The processes of one program file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub exe: String,
    pub path: Option<String>,
    pub publisher: Option<String>,
    pub kind: Kind,
    /// It has a window on screen, so it can be asked to close.
    pub windowed: bool,
    pub ram: u64,
    pub cpu_pct: Option<f64>,
    /// The startup item that starts it, and whether that item is on.
    pub startup: Option<StartupView>,
    /// The largest first.
    pub processes: Vec<ProcessView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Processes {
    pub cpu_pct: Option<f64>,
    pub count: usize,
    /// The largest first.
    pub groups: Vec<Group>,
    /// Seconds of watching left before anything can be called left over.
    pub leftovers_in: u64,
}

/// Why a process is still there after it was asked to end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// It was asked to close and did not, or has no window to ask.
    Running,
    /// A part of Windows; it was not touched.
    Protected,
    /// Windows did not allow it.
    Denied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Left {
    #[serde(flatten)]
    pub id: ProcessId,
    pub name: String,
    pub reason: Reason,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Ended {
    pub ended: usize,
    pub left: Vec<Left>,
}

/// A program that has a file open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Holder {
    #[serde(flatten)]
    pub id: ProcessId,
    pub name: String,
    pub kind: Kind,
}

impl Raw {
    pub fn id(&self) -> ProcessId {
        ProcessId { pid: self.pid, started: self.started }
    }
}

impl Look {
    fn by_pid(&self) -> HashMap<u32, &Raw> {
        self.processes.iter().map(|process| (process.pid, process)).collect()
    }

    /// CHYSTO and the web view that draws its window. Other programs it opened,
    /// such as the browser, are programs like any other.
    fn own_family(&self) -> HashSet<u32> {
        let mut family = HashSet::from([self.own]);
        let by_pid = self.by_pid();
        // Each pass finds the children of the ones found so far.
        loop {
            let found: Vec<u32> = self
                .processes
                .iter()
                .filter(|p| p.name.eq_ignore_ascii_case(WEB_VIEW) && !family.contains(&p.pid) && family.contains(&p.parent))
                .filter(|p| parent_of(p, &by_pid).is_some())
                .map(|p| p.pid)
                .collect();
            if found.is_empty() {
                return family;
            }
            family.extend(found);
        }
    }

    /// What may be done to each process.
    pub fn kinds(&self) -> HashMap<u32, Kind> {
        let own = self.own_family();
        self.processes.iter().map(|process| (process.pid, self.kind(process, &own))).collect()
    }

    fn kind(&self, process: &Raw, own: &HashSet<u32>) -> Kind {
        let Some(path) = &process.path else { return Kind::System };
        if process.critical || process.session != self.session || own.contains(&process.pid) {
            return Kind::System;
        }
        if in_folder(path, &self.windows) {
            let name = process.name.to_lowercase();
            if name == "explorer.exe" {
                return Kind::Explorer;
            }
            if WINDOWS_PARTS.contains(&name.as_str()) {
                return Kind::System;
            }
        }
        Kind::App
    }

    /// Sorts what was asked to end into what may be ended and what may not.
    /// A process that is already gone, or whose id belongs to another one by
    /// now, is in neither.
    pub fn allowed(&self, asked: &[ProcessId]) -> (Vec<&Raw>, Vec<Left>) {
        let kinds = self.kinds();
        let mut allowed = Vec::new();
        let mut refused = Vec::new();
        for process in self.processes.iter().filter(|process| asked.contains(&process.id())) {
            // Without a start time there is no telling it from the next one with its id.
            if kinds[&process.pid] == Kind::App && process.started > 0 {
                allowed.push(process);
            } else {
                refused.push(Left { id: process.id(), name: process.name.clone(), reason: Reason::Protected });
            }
        }
        (allowed, refused)
    }
}

/// The process that started `process`, if it still runs. An id taken over by a
/// younger process is not its parent.
fn parent_of<'a>(process: &Raw, by_pid: &HashMap<u32, &'a Raw>) -> Option<&'a Raw> {
    by_pid.get(&process.parent).copied().filter(|parent| parent.pid != process.pid && parent.started <= process.started)
}

fn in_folder(path: &str, folder: &str) -> bool {
    let (path, folder) = (path.to_lowercase(), folder.trim_end_matches('\\').to_lowercase());
    !folder.is_empty() && path.strip_prefix(&folder).is_some_and(|rest| rest.starts_with('\\'))
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// What is remembered of a process between two looks.
#[derive(Debug, Clone, Copy)]
struct Seen {
    cpu: u64,
    /// Since when its processor time has not moved.
    idle_since: u64,
    silent: bool,
}

/// Compares each look with the one before: load, idleness and silence only
/// show over time.
#[derive(Debug, Default)]
pub struct Watcher {
    seen: HashMap<ProcessId, Seen>,
    at: u64,
    cpu_all: u64,
    cpu_busy: u64,
    /// When the watching began.
    since: Option<u64>,
}

impl Watcher {
    /// Puts a look in order: programs with their processes, who is hung, who looks left over.
    pub fn sort(&mut self, look: &Look, facts: impl Fn(&str) -> Facts, startup: &[StartupView]) -> Processes {
        let since = *self.since.get_or_insert(look.at);
        let recent = self.at > 0 && look.at.saturating_sub(self.at) <= GAP_MS;
        let all = look.cpu_all.saturating_sub(self.cpu_all);
        let share = |used: u64| (recent && all > 0).then(|| (used as f64 / all as f64 * 100.0).min(100.0));

        let by_pid = look.by_pid();
        let kinds = look.kinds();
        let parents: HashSet<u32> = look.processes.iter().filter_map(|p| parent_of(p, &by_pid)).map(|p| p.pid).collect();
        let mut seen = HashMap::with_capacity(look.processes.len());
        let mut groups: HashMap<(Kind, String), Group> = HashMap::new();

        for process in &look.processes {
            let before = self.seen.get(&process.id());
            let idle_since = before.filter(|b| b.cpu == process.cpu).map_or(look.at, |b| b.idle_since);
            seen.insert(process.id(), Seen { cpu: process.cpu, idle_since, silent: process.silent });

            let kind = kinds[&process.pid];
            let key = process.path.as_deref().unwrap_or(&process.name).to_lowercase();
            let group = groups.entry((kind, key.clone())).or_insert_with(|| {
                let facts = process.path.as_deref().map(&facts).unwrap_or_default();
                Group {
                    id: format!("{kind:?}/{key}"),
                    name: facts.name.unwrap_or_else(|| process.name.clone()),
                    exe: process.name.clone(),
                    publisher: facts.publisher,
                    kind,
                    windowed: false,
                    ram: 0,
                    cpu_pct: None,
                    startup: process
                        .path
                        .as_deref()
                        .filter(|_| kind == Kind::App)
                        .and_then(|path| startup.iter().find(|s| starts(&s.item.command, path, |name| std::env::var(name).ok())))
                        .cloned(),
                    path: process.path.clone(),
                    processes: Vec::new(),
                }
            });
            let cpu_pct = before.and_then(|b| share(process.cpu.saturating_sub(b.cpu)));
            let started_by_windows = group.startup.is_some();
            group.windowed |= process.visible;
            group.ram += process.ram;
            group.cpu_pct = match (group.cpu_pct, cpu_pct) {
                (Some(a), Some(b)) => Some(a + b),
                (a, b) => a.or(b),
            };
            group.processes.push(ProcessView {
                id: process.id(),
                ram: process.ram,
                cpu_pct,
                hung: kind == Kind::App && process.silent && before.is_some_and(|b| b.silent),
                leftover: kind == Kind::App
                    && !started_by_windows
                    && !process.window
                    && process.started > 0
                    && look.at.saturating_sub(process.started) >= YOUNG_MS
                    && parent_of(process, &by_pid).is_none()
                    && !parents.contains(&process.pid)
                    && look.at.saturating_sub(idle_since) >= IDLE_MS,
            });
        }

        let busy = look.cpu_busy.saturating_sub(self.cpu_busy);
        let cpu_pct = share(busy);
        *self = Watcher { seen, at: look.at, cpu_all: look.cpu_all, cpu_busy: look.cpu_busy, since: Some(since) };

        let mut groups: Vec<Group> = groups.into_values().collect();
        for group in &mut groups {
            group.processes.sort_by(|a, b| b.ram.cmp(&a.ram).then(a.id.pid.cmp(&b.id.pid)));
        }
        groups.sort_by(|a, b| b.ram.cmp(&a.ram).then_with(|| a.id.cmp(&b.id)));
        Processes {
            cpu_pct,
            count: look.processes.len(),
            groups,
            leftovers_in: IDLE_MS.saturating_sub(look.at.saturating_sub(since)).div_ceil(1000),
        }
    }
}

/// Whether a startup command starts the program file at `path`. Understands
/// quotes, `%NAME%`, unquoted paths with spaces, and updaters that start the
/// program they keep (`Update.exe --processStart Discord.exe`).
pub fn starts(command: &str, path: &str, variable: impl Fn(&str) -> Option<String>) -> bool {
    let command = expand(command.trim(), variable).to_lowercase().replace('/', "\\");
    let path = path.to_lowercase();
    let (program, rest) = match command.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
        None => match command.find(".exe") {
            Some(at) => command.split_at(at + ".exe".len()),
            None => return false,
        },
    };
    if RUNNERS.contains(&file_name(program)) {
        return false;
    }
    if program == path {
        return true;
    }
    // The program an updater starts lives in the updater's own folder.
    let Some((_, target)) = rest.split_once("--processstart") else { return false };
    let target = target.trim_start_matches([' ', '=', '"']);
    let target = target.split(['"', ' ']).next().unwrap_or_default();
    let folder = &program[..program.len() - file_name(program).len()];
    !target.is_empty() && !folder.is_empty() && file_name(&path) == target && path.starts_with(folder)
}

/// Replaces `%NAME%` with the variable's value; an unknown one stays as it is.
fn expand(text: &str, variable: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%').and_then(|end| variable(&after[..end]).map(|value| (value, end))) {
            Some((value, end)) => {
                out.push_str(&value);
                rest = &after[end + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

/// Bytes as base64, for a picture inside a `data:` address.
pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let word = chunk.iter().fold(0u32, |word, byte| (word << 8) | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for place in 0..4 {
            if place <= chunk.len() {
                out.push(LETTERS[(word >> (18 - 6 * place)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}
