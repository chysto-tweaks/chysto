//! Installing CHYSTO for the current user, and removing it again.
//!
//! There is no separate setup program. The downloaded exe shows its own setup
//! screen, copies itself into the user's programs folder, adds the shortcuts and
//! the entry in the Windows apps list. Nothing here needs administrator rights.

use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

pub const EXE_NAME: &str = "CHYSTO.exe";
const LINK_NAME: &str = "CHYSTO.lnk";
/// The argument the Windows apps list starts CHYSTO with to remove it.
pub const UNINSTALL_ARG: &str = "--uninstall";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Chysto";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Which screen the window opens with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    App,
    Setup,
    Uninstall,
}

/// Where an installation lives.
#[derive(Clone, Debug)]
pub struct Layout {
    /// The folder the program is copied into.
    pub dir: PathBuf,
    /// The Start menu's folder of programs.
    pub start_menu: PathBuf,
    pub desktop: PathBuf,
    /// A file whose presence means the user chose to run without installing.
    pub portable_mark: PathBuf,
    /// Whether to keep an entry in the Windows apps list. Tests turn it off.
    pub registry: bool,
}

impl Layout {
    pub fn exe(&self) -> PathBuf {
        self.dir.join(EXE_NAME)
    }

    pub fn start_link(&self) -> PathBuf {
        self.start_menu.join(LINK_NAME)
    }

    pub fn desktop_link(&self) -> PathBuf {
        self.desktop.join(LINK_NAME)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub desktop: bool,
    pub start_menu: bool,
}

/// What went wrong, as a code the interface translates and the system's own words.
#[derive(Debug)]
pub struct Problem {
    pub code: &'static str,
    pub detail: String,
}

impl Problem {
    pub fn new(code: &'static str, detail: impl ToString) -> Self {
        Problem { code, detail: detail.to_string() }
    }
}

/// Whether two paths name the same existing file.
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
        _ => false,
    }
}

/// A copy the MSI package installed for the whole computer, in Program Files.
/// Whoever installed it keeps it up to date: it does not install or update itself.
pub fn managed(exe: &Path) -> bool {
    let Ok(exe) = fs::canonicalize(exe) else { return false };
    ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(std::env::var_os)
        .filter_map(|dir| fs::canonicalize(dir).ok())
        .any(|dir| exe.starts_with(dir))
}

/// The screen to open with: removal when asked for, the app when this is the
/// installed copy or the user chose to run without installing, otherwise setup.
pub fn stage(layout: &Layout, exe: &Path, args: &[String]) -> Stage {
    if args.iter().any(|arg| arg == UNINSTALL_ARG) {
        return Stage::Uninstall;
    }
    // The watch at sign-in shows what came back, never the first-run screen;
    // the start in the tray shows nothing at all.
    if same_file(exe, &layout.exe())
        || managed(exe)
        || layout.portable_mark.exists()
        || args.iter().any(|arg| arg == "--watch" || arg == "--tray")
    {
        return Stage::App;
    }
    Stage::Setup
}

/// Copies the program into its folder, sets the shortcuts as asked and lists it
/// among the Windows apps. Run again over an installed copy, it updates it.
pub fn install(layout: &Layout, source: &Path, options: Options, version: &str) -> Result<(), Problem> {
    fs::create_dir_all(&layout.dir).map_err(|e| Problem::new("setup_copy", e))?;
    let target = layout.exe();
    if !same_file(source, &target) {
        fs::copy(source, &target).map_err(|e| Problem::new("setup_copy", e))?;
    }
    set_link(&layout.start_link(), options.start_menu, &target, &layout.dir)?;
    set_link(&layout.desktop_link(), options.desktop, &target, &layout.dir)?;
    if layout.registry {
        register(layout, version).map_err(|e| Problem::new("setup_registry", e))?;
    }
    // An installed copy no longer needs the "runs without installing" mark.
    let _ = fs::remove_file(&layout.portable_mark);
    Ok(())
}

/// Starts the installed copy.
pub fn launch(layout: &Layout) -> io::Result<()> {
    Command::new(layout.exe()).current_dir(&layout.dir).spawn().map(|_| ())
}

/// Remembers that the user runs CHYSTO without installing it.
pub fn mark_portable(layout: &Layout) -> io::Result<()> {
    if let Some(parent) = layout.portable_mark.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&layout.portable_mark, b"")
}

/// Removes the shortcuts and the entry in the Windows apps list. The program
/// file stays: a running program cannot delete itself, see `remove_files_after_exit`.
pub fn uninstall(layout: &Layout) -> Result<(), Problem> {
    remove_file(&layout.start_link()).map_err(|e| Problem::new("setup_shortcut", e))?;
    remove_file(&layout.desktop_link()).map_err(|e| Problem::new("setup_shortcut", e))?;
    if layout.registry {
        match RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(UNINSTALL_KEY) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(Problem::new("setup_registry", e)),
        }
    }
    let _ = fs::remove_file(&layout.portable_mark);
    Ok(())
}

/// Deletes the program file, and its folder if nothing else is left in it,
/// two seconds from now: by then the program that asked has closed. A hidden
/// command prompt does it, because nothing of CHYSTO is running any more.
pub fn remove_files_after_exit(layout: &Layout) -> Result<(), Problem> {
    let (exe, dir) = (layout.exe(), layout.dir.clone());
    let plain = |path: &Path| path.to_str().filter(|text| !text.contains(['"', '%', '^', '!']) && !text.is_empty()).map(str::to_owned);
    let (Some(exe), Some(dir)) = (plain(&exe), plain(&dir)) else {
        return Err(Problem::new("setup_remove", dir.display()));
    };
    Command::new("cmd")
        .raw_arg(format!(r#"/d /c "ping -n 3 127.0.0.1 >nul & del /f /q "{exe}" & rmdir "{dir}"""#))
        .current_dir(std::env::temp_dir())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| Problem::new("setup_remove", e))
}

fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

// ---- The guarded copy ----
//
// A per-user install sits in `%LOCALAPPDATA%\Programs\Chysto`, a folder the
// account can change, so any program that account runs — not only one with
// administrator rights — can replace the exe or drop a DLL next to it. A
// scheduled task that ran that exe with the highest rights would then run
// whatever had been put there. So the sign-in tasks run a copy of CHYSTO kept
// in `%ProgramData%\Chysto`, next to the journal, in a folder locked down to
// administrators. A machine-wide (MSI) install already sits in Program Files
// and needs none of this.

/// The well-known SIDs the folder is locked to, which do not change with the
/// Windows display language: SYSTEM, the Administrators group, the Users group.
const SYSTEM_SID: &str = "*S-1-5-18";
const ADMINISTRATORS_SID: &str = "*S-1-5-32-544";
const USERS_SID: &str = "*S-1-5-32-545";
/// The guarded exe is renamed to this while a newer one takes its place, because
/// a running file can be renamed but not overwritten.
const GUARDED_OLD: &str = "CHYSTO.old.exe";

/// The folder the guarded copy and the journal live in: `%ProgramData%\Chysto`.
pub fn guarded_dir() -> Option<PathBuf> {
    std::env::var_os("ProgramData").map(|root| PathBuf::from(root).join("Chysto"))
}

/// The guarded copy the sign-in tasks run.
pub fn guarded_exe() -> Option<PathBuf> {
    guarded_dir().map(|dir| dir.join(EXE_NAME))
}

fn icacls(args: &[&str]) -> Result<(), Problem> {
    let output = Command::new("icacls").args(args).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| Problem::new("guard", e))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(Problem::new("guard", String::from_utf8_lossy(&output.stderr).trim().to_string()))
    }
}

/// Makes `%ProgramData%\Chysto` and locks it down so only SYSTEM and
/// administrators may change anything in it, while everyone may read and run.
/// Idempotent. Needs administrator rights. Returns the folder.
pub fn harden() -> Result<PathBuf, Problem> {
    let dir = guarded_dir().ok_or_else(|| Problem::new("guard", "ProgramData is not set"))?;
    fs::create_dir_all(&dir).map_err(|e| Problem::new("guard", e))?;
    let path = dir.to_string_lossy();
    // Drop the rights inherited from ProgramData, which let any account create files here.
    icacls(&[&path, "/inheritance:r"])?;
    icacls(&[
        &path,
        "/grant:r",
        &format!("{SYSTEM_SID}:(OI)(CI)F"),
        &format!("{ADMINISTRATORS_SID}:(OI)(CI)F"),
        &format!("{USERS_SID}:(OI)(CI)RX"),
    ])?;
    Ok(dir)
}

fn copy_guarded(source: &Path, exe: &Path) -> Result<(), Problem> {
    if same_file(source, exe) {
        return Ok(());
    }
    if let Err(error) = fs::copy(source, exe) {
        // A task may be running the guarded copy; move the running file aside first.
        if exe.exists() {
            if let Some(dir) = exe.parent() {
                let old = dir.join(GUARDED_OLD);
                let _ = fs::remove_file(&old);
                fs::rename(exe, &old).map_err(|_| Problem::new("guard", error))?;
            }
            fs::copy(source, exe).map_err(|e| Problem::new("guard", e))?;
        } else {
            return Err(Problem::new("guard", error));
        }
    }
    Ok(())
}

/// Puts `source` in the guarded folder, locks the folder down, and returns the
/// guarded copy's path. Needs administrator rights.
pub fn guard(source: &Path) -> Result<PathBuf, Problem> {
    let dir = harden()?;
    let _ = fs::remove_file(dir.join(GUARDED_OLD));
    let exe = dir.join(EXE_NAME);
    copy_guarded(source, &exe)?;
    Ok(exe)
}

/// Locks the folder down (the journal lives there too) and, only if the guarded
/// copy is already in use by a task, refreshes it from `source`. Does nothing
/// useful without administrator rights, and never fails loudly. The guarded copy
/// is removed on uninstall by `logon::remove_on_uninstall`, with the tasks.
pub fn reguard(source: &Path) {
    let _ = harden();
    if guarded_exe().is_some_and(|exe| exe.exists()) {
        let _ = guard(source);
    }
}

fn set_link(link: &Path, wanted: bool, target: &Path, dir: &Path) -> Result<(), Problem> {
    if !wanted {
        return remove_file(link).map_err(|e| Problem::new("setup_shortcut", e));
    }
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent).map_err(|e| Problem::new("setup_shortcut", e))?;
    }
    shortcut(link, target, dir).map_err(|e| Problem::new("setup_shortcut", e.message()))
}

/// Writes a `.lnk` file that starts `target` in `dir`.
fn shortcut(link: &Path, target: &Path, dir: &Path) -> windows::core::Result<()> {
    unsafe {
        // The thread may or may not have COM set up already; both are fine.
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let saved = (|| {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shell.SetPath(&HSTRING::from(target))?;
            shell.SetWorkingDirectory(&HSTRING::from(dir))?;
            shell.SetDescription(&HSTRING::from("CHYSTO"))?;
            shell.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)
        })();
        if started.is_ok() {
            CoUninitialize();
        }
        saved
    }
}

pub fn register(layout: &Layout, version: &str) -> io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(UNINSTALL_KEY)?;
    let exe = layout.exe();
    let size_kb = fs::metadata(&exe).map(|file| (file.len() / 1024) as u32).unwrap_or(0);
    key.set_value("DisplayName", &"CHYSTO")?;
    key.set_value("DisplayVersion", &version)?;
    key.set_value("Publisher", &"CHYSTO")?;
    key.set_value("DisplayIcon", &exe.as_os_str())?;
    key.set_value("InstallLocation", &layout.dir.as_os_str())?;
    key.set_value("UninstallString", &format!("\"{}\" {UNINSTALL_ARG}", exe.display()))?;
    key.set_value("EstimatedSize", &size_kb)?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A layout inside a fresh temporary folder, with a stand-in for the downloaded exe.
    fn sandbox(name: &str) -> (Layout, PathBuf) {
        let root = std::env::temp_dir().join(format!("chysto-setup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("download")).unwrap();
        let source = root.join("download").join("CHYSTO-portable.exe");
        fs::write(&source, b"not really a program").unwrap();
        let layout = Layout {
            dir: root.join("Programs").join("Chysto"),
            start_menu: root.join("Start Menu"),
            desktop: root.join("Desktop"),
            portable_mark: root.join("data").join("portable"),
            registry: false,
        };
        (layout, source)
    }

    #[test]
    fn the_guarded_copy_sits_in_programdata_beside_the_journal() {
        let exe = guarded_exe().expect("ProgramData is set on Windows");
        assert!(exe.ends_with(r"Chysto\CHYSTO.exe"));
        assert!(exe.starts_with(std::env::var("ProgramData").unwrap()));
    }

    #[test]
    fn a_fresh_copy_opens_with_setup_and_the_installed_one_with_the_app() {
        let (layout, source) = sandbox("stage");
        assert_eq!(stage(&layout, &source, &[]), Stage::Setup);
        install(&layout, &source, Options { desktop: true, start_menu: true }, "0.1.0").unwrap();
        assert_eq!(stage(&layout, &layout.exe(), &[]), Stage::App);
        // The downloaded copy still offers setup (as an update), and removal wins over both.
        assert_eq!(stage(&layout, &source, &[]), Stage::Setup);
        assert_eq!(stage(&layout, &layout.exe(), &[UNINSTALL_ARG.to_owned()]), Stage::Uninstall);
        // The watch at sign-in goes straight to the app, installed or not.
        assert_eq!(stage(&layout, &source, &["--watch".to_owned()]), Stage::App);
        assert_eq!(stage(&layout, &source, &["--tray".to_owned()]), Stage::App);
    }

    #[test]
    fn running_without_installing_is_remembered_until_an_install() {
        let (layout, source) = sandbox("portable");
        mark_portable(&layout).unwrap();
        assert_eq!(stage(&layout, &source, &[]), Stage::App);
        install(&layout, &source, Options { desktop: false, start_menu: false }, "0.1.0").unwrap();
        assert!(!layout.portable_mark.exists());
    }

    #[test]
    fn install_copies_the_program_and_makes_the_shortcuts_asked_for() {
        let (layout, source) = sandbox("install");
        install(&layout, &source, Options { desktop: false, start_menu: true }, "0.1.0").unwrap();
        assert_eq!(fs::read(layout.exe()).unwrap(), b"not really a program");
        assert!(fs::metadata(layout.start_link()).unwrap().len() > 0);
        assert!(!layout.desktop_link().exists());

        // Installing again updates the copy and follows the new choice of shortcuts.
        fs::write(&source, b"a newer program").unwrap();
        install(&layout, &source, Options { desktop: true, start_menu: false }, "0.2.0").unwrap();
        assert_eq!(fs::read(layout.exe()).unwrap(), b"a newer program");
        assert!(layout.desktop_link().exists());
        assert!(!layout.start_link().exists());
    }

    #[test]
    fn uninstall_takes_the_shortcuts_away_and_the_files_follow_after_exit() {
        let (layout, source) = sandbox("uninstall");
        install(&layout, &source, Options { desktop: true, start_menu: true }, "0.1.0").unwrap();
        uninstall(&layout).unwrap();
        assert!(!layout.start_link().exists() && !layout.desktop_link().exists());
        assert!(layout.exe().exists());

        remove_files_after_exit(&layout).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        while layout.dir.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(!layout.dir.exists());
        // Uninstalling what is not there is not an error.
        uninstall(&layout).unwrap();
    }

    #[test]
    fn a_folder_with_other_files_in_it_is_left_in_place() {
        let (layout, source) = sandbox("keep");
        install(&layout, &source, Options { desktop: false, start_menu: false }, "0.1.0").unwrap();
        fs::write(layout.dir.join("notes.txt"), b"mine").unwrap();
        remove_files_after_exit(&layout).unwrap();
        let deadline = Instant::now() + Duration::from_secs(15);
        while layout.exe().exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(200));
        }
        std::thread::sleep(Duration::from_millis(500));
        assert!(!layout.exe().exists());
        assert!(layout.dir.join("notes.txt").exists());
    }
}
