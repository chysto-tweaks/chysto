//! The window's side of CHYSTO: the commands that hand the interface to the engine.
//!
//! Run as administrator, the engine changes Windows for real and keeps its
//! journal in `%ProgramData%\Chysto`. Without the rights, or with `--trial`,
//! it is in trial mode: it reads the real state of Windows, but every tweak
//! write stays in memory. Installing programs and saving profile files are
//! real either way: they go through winget and the file dialogs. So is
//! installing CHYSTO itself, which the `setup` module does for the current user.

mod cli;
mod elevation;
mod instance;
mod logon;
mod settings;
mod setup;
mod tray;
mod update;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use chysto_engine::app::{App, Applied, DnsView, Preview, Recorded, RolledBack, Snapshot, StartupView};
use chysto_engine::apps::{install_all, InstallReport, PackageManager, Progress, Upgrade};
use chysto_engine::backend::{Mode, Overlay};
use chysto_engine::catalog::Catalog;
use chysto_engine::cleanup::{Cleaned, Cleaner, Found, Spot};
use chysto_engine::dns::DnsChoice;
use chysto_engine::hardware::Hardware;
use chysto_engine::journal::Journal;
use chysto_engine::model::{Hive, StartupList};
use chysto_engine::processes::{self, Ended, Holder, ProcessId, Processes, Watcher};
use chysto_engine::profile::{Loaded, ProfileDns, MAX_BYTES};
use chysto_engine::programs::{InstalledProgram, Root};
use chysto_engine::unattend;
use chysto_engine::windows::{journal_path, WindowsBackend, WindowsCleaner};
use chysto_engine::winget::Winget;
use chysto_engine::{Error, ProfileProblem};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, RunEvent, State, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

type Engine = Mutex<App<Mode<WindowsBackend>>>;

/// Why a run with administrator rights is in trial mode all the same: the
/// journal on disk could not be read, and writing without it is not safe.
struct JournalProblem(Option<String>);

/// Set while programs are being installed, so two runs never overlap.
struct Installing(AtomicBool);

/// How many commands are writing to Windows right now. CHYSTO does not quit,
/// and does not drop its window, in the middle of one.
static WRITING: AtomicUsize = AtomicUsize::new(0);

/// Counts one writing command for as long as it lives.
struct Writing;

impl Writing {
    fn start() -> Self {
        WRITING.fetch_add(1, Ordering::SeqCst);
        Writing
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        WRITING.fetch_sub(1, Ordering::SeqCst);
    }
}

fn busy(app: &AppHandle) -> bool {
    WRITING.load(Ordering::SeqCst) > 0 || app.state::<Installing>().0.load(Ordering::SeqCst)
}

/// Whether this run is in trial mode. Kept outside the engine, which stays
/// locked for as long as a run takes.
struct Trial(bool);

impl Trial {
    fn refuse(&self) -> Result<(), Fault> {
        if self.0 { Err(Fault::new("trial_only", "")) } else { Ok(()) }
    }
}

/// The looks at the running programs so far, and the startup items they are matched with.
#[derive(Default)]
struct Watching(Mutex<(Watcher, Vec<StartupView>)>);

/// Where the tray icon sends the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Processes,
    Hung,
    Tools,
}

/// The place a window that is still being made should open at.
#[derive(Default)]
struct Opening(Mutex<Option<Place>>);

/// What a failed command sends to the interface: a code it translates, and
/// the detail that needs no translation (an id, a path, the system's own words).
#[derive(Debug, Serialize)]
struct Fault {
    code: &'static str,
    detail: String,
}

impl Fault {
    fn new(code: &'static str, detail: impl ToString) -> Self {
        Fault { code, detail: detail.to_string() }
    }

    /// Something went wrong inside the window itself, not in the engine.
    fn internal(error: impl ToString) -> Self {
        Fault::new("backend", error)
    }
}

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        Fault { code: error.code(), detail: error.detail() }
    }
}

impl From<std::io::Error> for Fault {
    fn from(error: std::io::Error) -> Self {
        Fault::new("io", error)
    }
}

impl From<setup::Problem> for Fault {
    fn from(problem: setup::Problem) -> Self {
        Fault { code: problem.code, detail: problem.detail }
    }
}

fn locked<T>(
    engine: &State<Engine>,
    run: impl FnOnce(&mut App<Mode<WindowsBackend>>) -> Result<T, Error>,
) -> Result<T, Fault> {
    let mut app = engine.lock().map_err(Fault::internal)?;
    Ok(run(&mut app)?)
}

/// Like `locked`, for a command that writes. The journal is read again first:
/// the command line may have added runs since.
fn writing<T>(
    engine: &State<Engine>,
    run: impl FnOnce(&mut App<Mode<WindowsBackend>>) -> Result<T, Error>,
) -> Result<T, Fault> {
    let _writing = Writing::start();
    locked(engine, |app| {
        app.journal.refresh();
        run(app)
    })
}

// These four run off the main thread: a real apply can take minutes, and the
// window has to stay alive meanwhile.
#[tauri::command(async)]
fn snapshot(engine: State<Engine>) -> Result<Snapshot, Fault> {
    locked(&engine, |app| {
        app.journal.refresh();
        Ok(app.snapshot())
    })
}

#[tauri::command(async)]
fn preview(engine: State<Engine>, wanted: Vec<(String, bool)>) -> Result<Preview, Fault> {
    locked(&engine, |app| app.preview(&wanted))
}

#[tauri::command(async)]
fn apply(engine: State<Engine>, wanted: Vec<(String, bool)>) -> Result<Applied, Fault> {
    writing(&engine, |app| app.apply(&wanted))
}

#[tauri::command(async)]
fn revert(engine: State<Engine>, session: u64) -> Result<RolledBack, Fault> {
    writing(&engine, |app| app.revert(session))
}

#[derive(serde::Serialize)]
struct Gauge {
    usage: Option<chysto_engine::model::Usage>,
    /// A run in the journal has just got its measurement after a restart, so
    /// the journal on screen is out of date.
    settled: bool,
}

/// What the computer is using right now. The window asks every few seconds.
#[tauri::command(async)]
fn usage(engine: State<Engine>) -> Result<Gauge, Fault> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    locked(&engine, |app| {
        // A journal that cannot be saved must not stop the gauge.
        let settled = app.settle_usage(now, chysto_engine::windows::uptime_secs()).unwrap_or(false);
        Ok(Gauge { usage: app.usage(), settled })
    })
}

/// Lowercase winget ids of the installed programs. Takes about a second.
#[tauri::command(async)]
fn installed_apps() -> Result<Vec<String>, Fault> {
    let mut ids: Vec<String> = Winget.installed()?.into_iter().collect();
    ids.sort();
    Ok(ids)
}

/// Installs catalog programs through winget, reporting each one as it goes.
#[tauri::command(async)]
fn install_apps(
    engine: State<Engine>,
    installing: State<Installing>,
    ids: Vec<String>,
    on_progress: Channel<Progress>,
) -> Result<InstallReport, Fault> {
    if installing.0.swap(true, Ordering::SeqCst) {
        return Err(Fault::new("busy", ""));
    }
    // The engine is not locked while winget runs, so the rest of the window stays usable.
    let catalog = engine.lock().map(|app| app.catalog.clone()).map_err(Fault::internal);
    let result = catalog.and_then(|catalog| {
        install_all(&catalog, &mut Winget, &ids, |progress| {
            let _ = on_progress.send(progress.clone());
        })
        .map_err(Fault::from)
    });
    installing.0.store(false, Ordering::SeqCst);
    result
}

/// The programs winget has a newer version of. Reads only; takes a few seconds.
#[tauri::command(async)]
fn app_updates() -> Result<Vec<Upgrade>, Fault> {
    Ok(Winget.upgrades()?)
}

/// Updates every program winget has a newer version of, passing on what
/// winget says as it goes. Resolves to its last sentence.
#[tauri::command(async)]
fn update_apps(installing: State<Installing>, on_line: Channel<String>) -> Result<String, Fault> {
    if installing.0.swap(true, Ordering::SeqCst) {
        return Err(Fault::new("busy", ""));
    }
    let result = Winget.upgrade_all(|line| {
        let _ = on_line.send(line.to_string());
    });
    installing.0.store(false, Ordering::SeqCst);
    Ok(result?)
}

/// A file name made of the profile's name, without characters Windows refuses.
fn profile_file_name(name: &str) -> String {
    let stem: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '-' }).collect();
    let stem = stem.trim().trim_matches('-');
    format!("{}.chysto", if stem.is_empty() { "profile" } else { stem })
}

/// Asks where to save and writes the profile there. `None` when the dialog was cancelled.
#[tauri::command(async)]
fn save_profile(
    window: WebviewWindow,
    engine: State<Engine>,
    name: String,
    tweaks: Vec<String>,
    apps: Vec<String>,
) -> Result<Option<String>, Fault> {
    let profile = locked(&engine, |app| app.profile(&name, &tweaks, &apps))?;
    let text = profile.to_json()?;
    let chosen = window
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("CHYSTO", &["chysto"])
        .set_file_name(profile_file_name(&profile.name))
        .blocking_save_file();
    let Some(chosen) = chosen else { return Ok(None) };
    let path = chosen.into_path().map_err(Fault::internal)?;
    std::fs::write(&path, text)?;
    Ok(Some(path.display().to_string()))
}

/// Asks for a profile file and sorts it against the catalog. `None` when cancelled.
#[tauri::command(async)]
fn open_profile(window: WebviewWindow, engine: State<Engine>) -> Result<Option<Loaded>, Fault> {
    let chosen = window.dialog().file().set_parent(&window).add_filter("CHYSTO", &["chysto"]).blocking_pick_file();
    let Some(chosen) = chosen else { return Ok(None) };
    let path = chosen.into_path().map_err(Fault::internal)?;
    if std::fs::metadata(&path)?.len() > MAX_BYTES as u64 {
        return Err(Error::Profile(ProfileProblem::TooLarge).into());
    }
    // A file that is not text is not a profile either.
    let text = std::fs::read_to_string(&path).map_err(|_| Error::Profile(ProfileProblem::NotAProfile))?;
    locked(&engine, |app| app.load_profile(&text)).map(Some)
}

/// Where the Support button leads. The address is fixed here, never taken from the interface.
const SUPPORT_URL: &str = "https://ko-fi.com/olehvoloshyn";

/// Opens the project's donation page in the default browser.
#[tauri::command]
fn open_support(app: AppHandle) -> Result<(), Fault> {
    app.opener().open_url(SUPPORT_URL, None::<&str>).map_err(Fault::internal)
}

/// Opens a page of Windows that a guide step links to. Any other address is refused.
#[tauri::command]
fn open_link(app: AppHandle, engine: State<Engine>, uri: String) -> Result<(), Fault> {
    let listed = engine.lock().map(|engine| engine.catalog.has_link(&uri)).map_err(Fault::internal)?;
    if !listed {
        return Err(Fault::new("link_refused", uri));
    }
    app.opener().open_url(uri, None::<&str>).map_err(Fault::internal)
}

// ---- Tools ----

#[tauri::command(async)]
fn startup_items(engine: State<Engine>) -> Result<Vec<StartupView>, Fault> {
    locked(&engine, |app| app.startup())
}

#[tauri::command(async)]
fn set_startup(engine: State<Engine>, hive: Hive, list: StartupList, name: String, enabled: bool) -> Result<Recorded, Fault> {
    writing(&engine, |app| app.set_startup(hive, list, &name, enabled))
}

#[tauri::command(async)]
fn dns_state(engine: State<Engine>) -> Result<Vec<DnsView>, Fault> {
    locked(&engine, |app| app.dns())
}

#[tauri::command(async)]
fn set_dns(engine: State<Engine>, choice: DnsChoice, encrypted: bool) -> Result<Recorded, Fault> {
    writing(&engine, |app| app.set_dns(choice, encrypted))
}

/// The DNS servers and startup items of a profile, as one journal run.
#[tauri::command(async)]
fn apply_profile_extras(engine: State<Engine>, dns: Option<ProfileDns>, startup_off: Vec<String>) -> Result<Recorded, Fault> {
    writing(&engine, |app| app.apply_profile_extras(dns, &startup_off))
}

/// Battery, disks and problem devices. Reads only; takes a few seconds.
#[tauri::command(async)]
fn pc_health() -> Result<chysto_engine::health::Health, Fault> {
    Ok(chysto_engine::windows::health()?)
}

/// The programs a person can remove, as Settings lists them. Reads only.
#[tauri::command(async)]
fn installed_programs() -> Vec<InstalledProgram> {
    chysto_engine::windows::installed_programs()
}

/// Runs a listed program's own uninstaller and waits until it is gone. Cannot
/// be undone, so it is refused in trial mode, which writes nothing.
#[tauri::command(async)]
fn uninstall_program(engine: State<Engine>, installing: State<Installing>, root: Root, key: String) -> Result<(), Fault> {
    if engine.lock().map_err(Fault::internal)?.trial {
        return Err(Fault::new("trial_only", ""));
    }
    if installing.0.swap(true, Ordering::SeqCst) {
        return Err(Fault::new("busy", ""));
    }
    let result = chysto_engine::windows::uninstall_program(root, &key);
    installing.0.store(false, Ordering::SeqCst);
    Ok(result?)
}

/// Microsoft Defender's own status, for the Defender walkthrough to show. Reads only.
#[tauri::command(async)]
fn defender_state() -> chysto_engine::windows::DefenderState {
    chysto_engine::windows::defender_state()
}

/// How much each cleanup spot holds. Reads only; takes a few seconds.
#[tauri::command(async)]
fn cleanup_scan() -> Vec<Found> {
    WindowsCleaner.scan()
}

/// Deletes the chosen spots for good. Refused in trial mode, which writes nothing.
#[tauri::command(async)]
fn cleanup_run(engine: State<Engine>, spots: Vec<Spot>) -> Result<Vec<Cleaned>, Fault> {
    if engine.lock().map_err(Fault::internal)?.trial {
        return Err(Fault::new("trial_only", ""));
    }
    let _writing = Writing::start();
    Ok(WindowsCleaner.clean(&spots))
}

// ---- Running programs ----

/// What is running right now, by program. Reads only.
#[tauri::command(async)]
fn processes(engine: State<Engine>, watching: State<Watching>) -> Result<Processes, Fault> {
    let mut watching = watching.0.lock().map_err(Fault::internal)?;
    let (watcher, startup) = &mut *watching;
    // While the engine is busy with a run the last list of startup items will do.
    if let Ok(app) = engine.try_lock()
        && let Ok(items) = app.startup()
    {
        *startup = items;
    }
    Ok(processes::look(watcher, startup)?)
}

/// Asks programs to close, or with `force` ends them. What was not saved in
/// them is lost, so trial mode refuses, and the engine refuses for parts of Windows.
#[tauri::command(async)]
fn end_processes(trial: State<Trial>, ids: Vec<ProcessId>, force: bool) -> Result<Ended, Fault> {
    trial.refuse()?;
    Ok(processes::end(&ids, force)?)
}

#[tauri::command(async)]
fn process_icon(path: String) -> Option<String> {
    processes::icon(&path)
}

#[derive(Serialize)]
struct FileHolders {
    path: String,
    holders: Vec<Holder>,
}

/// Asks for a file and says which programs have it open. `None` when cancelled.
#[tauri::command(async)]
fn file_holders(window: WebviewWindow) -> Result<Option<FileHolders>, Fault> {
    let Some(chosen) = window.dialog().file().set_parent(&window).blocking_pick_file() else { return Ok(None) };
    let path = chosen.into_path().map_err(Fault::internal)?;
    let holders = processes::holders(&path)?;
    Ok(Some(FileHolders { path: path.display().to_string(), holders }))
}

/// Closes the taskbar and the folder windows and opens the taskbar again.
#[tauri::command(async)]
fn restart_explorer(trial: State<Trial>) -> Result<(), Fault> {
    trial.refuse()?;
    if processes::restart_explorer()? { Ok(()) } else { Err(Fault::new("no_shell", "")) }
}

/// Writes a drive for a clean install of Windows: the answer file, this
/// program and a profile of the given settings and programs. Asks for the
/// drive unless `folder` names it. `None` when the dialog was cancelled.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
fn make_usb(
    window: WebviewWindow,
    engine: State<Engine>,
    name: String,
    tweaks: Vec<String>,
    apps: Vec<String>,
    options: unattend::Options,
    folder: Option<String>,
    replace: bool,
) -> Result<Option<String>, Fault> {
    if let Err(refusal) = unattend::check_user(&options.user) {
        return Err(Fault::new(refusal_code(refusal), ""));
    }
    let profile = locked(&engine, |app| app.profile(&name, &tweaks, &apps))?.to_json()?;
    let root = match folder {
        Some(folder) => std::path::PathBuf::from(folder),
        None => {
            let Some(chosen) = window.dialog().file().set_parent(&window).blocking_pick_folder() else { return Ok(None) };
            chosen.into_path().map_err(Fault::internal)?
        }
    };
    let exe = std::env::current_exe()?;
    match unattend::write(&root, &options, &profile, &exe, replace)? {
        Ok(()) => Ok(Some(root.display().to_string())),
        Err(refusal) => Err(Fault::new(refusal_code(refusal), root.display())),
    }
}

fn refusal_code(refusal: unattend::Refusal) -> &'static str {
    match refusal {
        unattend::Refusal::BadUser => "usb_bad_user",
        unattend::Refusal::ReservedUser => "usb_reserved_user",
        unattend::Refusal::Exists => "usb_exists",
    }
}

// ---- About CHYSTO: version, updates, the watch at sign-in ----

#[derive(Serialize)]
struct About {
    version: &'static str,
    /// This copy is the installed one, so it can update itself.
    installed: bool,
    /// Installed for the whole computer from the MSI package; updated by whoever installed it.
    managed: bool,
    check_updates: bool,
    /// Whether the watch runs at sign-in.
    watch_at_logon: bool,
    /// Whether the weekly cleanup is scheduled.
    cleanup_weekly: bool,
    /// Closing the window leaves CHYSTO in the tray.
    tray: bool,
    /// Whether CHYSTO starts in the tray at sign-in.
    tray_at_logon: bool,
}

#[tauri::command(async)]
fn about(app: AppHandle) -> Result<About, Fault> {
    let layout = layout(&app)?;
    let settings = settings::load();
    Ok(About {
        version: env!("CARGO_PKG_VERSION"),
        installed: std::env::current_exe().is_ok_and(|exe| setup::same_file(&exe, &layout.exe())),
        managed: std::env::current_exe().is_ok_and(|exe| setup::managed(&exe)),
        check_updates: settings.check_updates,
        watch_at_logon: logon::exists(),
        cleanup_weekly: logon::cleanup_exists(),
        tray: settings.tray,
        tray_at_logon: settings.tray && logon::tray_exists(),
    })
}

#[tauri::command]
fn set_check_updates(on: bool) -> Result<(), Fault> {
    Ok(settings::change(|settings| settings.check_updates = on)?)
}

/// Keeps CHYSTO in the tray when its window is closed, or stops doing so.
#[tauri::command(async)]
fn set_tray(app: AppHandle, on: bool) -> Result<(), Fault> {
    settings::change(|settings| settings.tray = on)?;
    if on {
        return tray::start(&app).map_err(Fault::internal);
    }
    tray::stop(&app);
    // Without the rights the task stays, but what it starts sees the setting and closes at once.
    if logon::tray_exists()
        && let Ok(exe) = std::env::current_exe()
    {
        let _ = logon::set_tray(false, &exe);
    }
    Ok(())
}

/// Starts CHYSTO in the tray at sign-in, or stops doing so. It needs administrator rights.
#[tauri::command(async)]
fn set_tray_at_logon(trial: State<Trial>, on: bool) -> Result<(), Fault> {
    trial.refuse()?;
    logon::set_tray(on, &task_exe(on)?).map_err(|e| Fault::new("tray_task", e))
}

/// The window's language, for the tray icon to follow.
#[tauri::command(async)]
fn set_lang(app: AppHandle, lang: settings::Lang) -> Result<(), Fault> {
    settings::change(|settings| settings.lang = lang)?;
    tray::speak(&app, lang);
    Ok(())
}

/// Where the tray icon wanted this window to open. Asked once by a new window.
#[tauri::command]
fn opening_place(opening: State<Opening>) -> Option<Place> {
    opening.0.lock().ok()?.take()
}

/// The exe a sign-in task should run. A per-user or portable copy lives where
/// the account can change it, so turning a task on puts a copy in a folder only
/// administrators can change and points the task there; a machine-wide (MSI)
/// copy already sits in such a place. Turning a task off only deletes it, so the
/// path does not matter then.
fn task_exe(on: bool) -> Result<std::path::PathBuf, Fault> {
    let current = std::env::current_exe()?;
    if !on || setup::managed(&current) {
        return Ok(current);
    }
    Ok(setup::guard(&current)?)
}

/// Turns the watch at sign-in on or off. It needs administrator rights.
#[tauri::command(async)]
fn set_watch_at_logon(engine: State<Engine>, on: bool) -> Result<(), Fault> {
    if engine.lock().map_err(Fault::internal)?.trial {
        return Err(Fault::new("trial_only", ""));
    }
    logon::set(on, &task_exe(on)?).map_err(|e| Fault::new("watch_task", e))
}

/// Turns the weekly cleanup of the safe spots on or off. It needs administrator rights.
#[tauri::command(async)]
fn set_cleanup_weekly(engine: State<Engine>, on: bool) -> Result<(), Fault> {
    if engine.lock().map_err(Fault::internal)?.trial {
        return Err(Fault::new("trial_only", ""));
    }
    logon::set_cleanup(on, &task_exe(on)?).map_err(|e| Fault::new("cleanup_task", e))
}

/// A newer release, if there is one and the user wants to know.
#[tauri::command(async)]
fn check_update(updates: State<Mutex<Option<update::Available>>>) -> Result<Option<update::Available>, Fault> {
    if !settings::load().check_updates {
        return Ok(None);
    }
    let found = update::check();
    *updates.lock().map_err(Fault::internal)? = found.clone();
    Ok(found)
}

/// Downloads the release found by `check_update`, checks its hash, puts it in
/// place of the installed copy and starts it. A copy run without installing
/// gets the release page instead.
#[tauri::command(async)]
fn install_update(app: AppHandle, updates: State<Mutex<Option<update::Available>>>) -> Result<(), Fault> {
    let layout = layout(&app)?;
    let installed = std::env::current_exe().is_ok_and(|exe| setup::same_file(&exe, &layout.exe()));
    if !installed {
        return app.opener().open_url(update::RELEASES_PAGE, None::<&str>).map_err(Fault::internal);
    }
    let Some(found) = updates.lock().map_err(Fault::internal)?.clone() else {
        return Err(Fault::new("update_none", ""));
    };
    let folder = update_folder(&app)?;
    let new = update::download(&found, &folder)?;
    update::replace(&layout, &new, &found.version)?;
    // The sign-in tasks run a guarded copy; keep it in step with the new version.
    if elevation::is_elevated() {
        setup::reguard(&layout.exe());
    }
    hand_over(&app, || setup::launch(&layout).map_err(|e| Fault::new("setup_launch", e)))?;
    app.exit(0);
    Ok(())
}

fn update_folder(app: &AppHandle) -> Result<std::path::PathBuf, Fault> {
    Ok(app.path().local_data_dir().map_err(Fault::internal)?.join("Chysto").join("update"))
}

/// Where CHYSTO installs for this user: the same places Windows gives other per-user programs.
fn layout(app: &AppHandle) -> Result<setup::Layout, Fault> {
    let path = app.path();
    let local = path.local_data_dir().map_err(Fault::internal)?;
    Ok(setup::Layout {
        dir: local.join("Programs").join("Chysto"),
        start_menu: path.data_dir().map_err(Fault::internal)?.join(r"Microsoft\Windows\Start Menu\Programs"),
        desktop: path.desktop_dir().map_err(Fault::internal)?,
        portable_mark: local.join("Chysto").join("portable"),
        registry: true,
    })
}

/// The screen this run opens with. A development build always opens the app.
fn opening_stage(layout: &setup::Layout) -> setup::Stage {
    if cfg!(debug_assertions) {
        return setup::Stage::App;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match std::env::current_exe() {
        Ok(exe) => setup::stage(layout, &exe, &args),
        Err(_) => setup::Stage::App,
    }
}

/// A size cut down to the work area of the screen the window is on: a laptop
/// with a 1366×768 screen has only about 720 points of height above the taskbar.
fn fit(window: &WebviewWindow, width: f64, height: f64) -> (f64, f64) {
    let monitor = window.current_monitor().ok().flatten().or_else(|| window.primary_monitor().ok().flatten());
    match monitor {
        Some(monitor) => {
            let area = monitor.work_area().size.to_logical::<f64>(monitor.scale_factor());
            (width.min(area.width), height.min(area.height))
        }
        None => (width, height),
    }
}

/// The app's window is large and resizable; setup and removal are a small fixed card.
fn shape(window: &WebviewWindow, stage: setup::Stage) -> tauri::Result<()> {
    if stage == setup::Stage::App {
        let (width, height) = fit(window, 1280.0, 820.0);
        window.set_resizable(true)?;
        window.set_maximizable(true)?;
        window.set_min_size(Some(LogicalSize::new(width.min(1080.0), height.min(680.0))))?;
        window.set_size(LogicalSize::new(width, height))?;
    } else {
        window.set_min_size(None::<LogicalSize<f64>>)?;
        window.set_size(LogicalSize::new(920.0, 560.0))?;
        window.set_resizable(false)?;
        window.set_maximizable(false)?;
    }
    window.center()
}

#[derive(Serialize)]
struct SetupState {
    stage: setup::Stage,
    dir: String,
    /// A copy is already installed.
    installed: bool,
    /// This copy runs from somewhere else than the install folder.
    portable: bool,
    /// The journal on disk could not be read, so this run stays in trial mode.
    journal_problem: Option<String>,
}

#[tauri::command]
fn setup_state(app: AppHandle, journal: State<JournalProblem>) -> Result<SetupState, Fault> {
    let layout = layout(&app)?;
    let own = std::env::current_exe().map(|exe| setup::same_file(&exe, &layout.exe())).unwrap_or(false);
    Ok(SetupState {
        stage: opening_stage(&layout),
        dir: layout.dir.display().to_string(),
        installed: layout.exe().exists(),
        portable: !own && !cfg!(debug_assertions) && !std::env::current_exe().is_ok_and(|exe| setup::managed(&exe)),
        journal_problem: journal.0.clone(),
    })
}

/// Gives the window the size of a screen.
#[tauri::command]
fn setup_show(window: WebviewWindow, stage: setup::Stage) -> Result<(), Fault> {
    shape(&window, stage).map_err(Fault::internal)
}

/// Remembers that the user runs CHYSTO without installing, and opens the app.
#[tauri::command]
fn setup_skip(app: AppHandle, window: WebviewWindow) -> Result<(), Fault> {
    setup::mark_portable(&layout(&app)?)?;
    if instance::call(instance::Signal::Show) || start_with_rights() {
        app.exit(0);
        return Ok(());
    }
    settle_in(&app);
    shape(&window, setup::Stage::App).map_err(Fault::internal)
}

/// Locks down `%ProgramData%\Chysto` and makes sure any sign-in task runs the
/// guarded copy there, not a per-user file the account can change. Run elevated
/// at startup, so a task made by an older CHYSTO — which ran the per-user exe —
/// is moved onto the guarded copy. Never fails loudly.
fn guard_tasks() {
    let Ok(current) = std::env::current_exe() else { return };
    let have_tasks = logon::exists() || logon::cleanup_exists() || logon::tray_exists();
    // A machine-wide copy already sits where only administrators can change it,
    // and so does the guarded copy itself: for them, only harden the journal folder.
    let own = setup::guarded_exe().is_some_and(|guarded| setup::same_file(&guarded, &current));
    if setup::managed(&current) || own || !have_tasks {
        setup::reguard(&current);
        return;
    }
    if let Ok(guarded) = setup::guard(&current) {
        let _ = logon::move_to(&guarded);
    }
}

/// Makes this copy the one that runs in this Windows session, and puts the
/// tray icon up when the user wants it. A copy started in the same moment may
/// have been faster: then that one shows its window and this one closes.
fn settle_in(app: &AppHandle) {
    if !listen(app) && instance::call(instance::Signal::Show) {
        std::process::exit(0);
    }
    // An update leaves the previous program file behind; it is no longer running.
    // Only the copy that runs tidies up: a second one, started while the first
    // downloads the next version, would delete the download.
    if let (Ok(layout), Ok(folder)) = (layout(app), update_folder(app)) {
        update::tidy(&layout, &folder);
    }
    // Run elevated, secure the sign-in tasks and the ProgramData folder (the
    // journal lives there), off the main thread so the window is not held up.
    if elevation::is_elevated() {
        std::thread::spawn(guard_tasks);
    }
    if settings::load().tray
        && let Err(error) = tray::start(app)
    {
        eprintln!("the tray icon could not be made: {error}");
    }
}

/// `false` when another copy already listens.
fn listen(app: &AppHandle) -> bool {
    let app = app.clone();
    instance::claim(move |signal| match signal {
        instance::Signal::Show => open_window(&app, None),
        instance::Signal::Quit if !busy(&app) => app.exit(0),
        instance::Signal::Quit => {}
    })
}

/// Starts a copy that takes over from this one. This copy steps aside first,
/// or the new one would find it running and close; if the start fails, it comes back.
fn hand_over(app: &AppHandle, start: impl FnOnce() -> Result<(), Fault>) -> Result<(), Fault> {
    instance::release();
    start().inspect_err(|_| {
        listen(app);
    })
}

/// How long another copy gets to close before its file is replaced or deleted.
const CLOSING: Duration = Duration::from_secs(5);

/// Closes the copy that sits in the tray, if there is one.
fn close_other() -> Result<(), Fault> {
    if instance::quit_other(CLOSING) { Ok(()) } else { Err(Fault::new("still_running", "")) }
}

/// Brings the window to the front, or makes a new one when it was closed.
/// Works on its own thread: making a web view inside an event of the main
/// thread would hang.
pub(crate) fn open_window(app: &AppHandle, place: Option<Place>) {
    static MAKING: Mutex<()> = Mutex::new(());
    let app = app.clone();
    std::thread::spawn(move || {
        // Two quick clicks must not make two windows.
        let _one_at_a_time = MAKING.lock();
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
            if let Some(place) = place {
                let _ = window.emit("place", place);
            }
            return;
        }
        if let Ok(mut opening) = app.state::<Opening>().0.lock() {
            *opening = place;
        }
        let stage = layout(&app).map_or(setup::Stage::App, |layout| opening_stage(&layout));
        if let Err(error) = make_window(&app, stage) {
            eprintln!("the window could not be made: {error}");
        }
    });
}

/// Makes the window described in `tauri.conf.json`. It starts hidden so that
/// it first appears in the right size.
fn make_window(app: &AppHandle, stage: setup::Stage) -> tauri::Result<()> {
    let config = app.config().app.windows.first().expect("the window is described in tauri.conf.json");
    let window = WebviewWindowBuilder::from_config(app, config)?.build()?;
    let _ = shape(&window, stage);
    window.show()?;
    window.set_focus()
}

/// Starts CHYSTO again as administrator when this run could not change
/// Windows but is meant to. `true` when the new copy took over.
fn start_with_rights() -> bool {
    !elevation::wants_trial() && !elevation::is_elevated() && elevation::can_elevate() && elevation::relaunch_elevated()
}

/// The button that leaves trial mode: starts CHYSTO again as administrator and closes this copy.
#[tauri::command]
fn elevate(app: AppHandle) -> Result<(), Fault> {
    if !elevation::can_elevate() {
        return Err(Fault::new("standard_account", ""));
    }
    hand_over(&app, || {
        if elevation::relaunch_elevated() { Ok(()) } else { Err(Fault::new("elevation_declined", "")) }
    })?;
    app.exit(0);
    Ok(())
}

/// Installs for this user, starts the installed copy and closes this one.
#[tauri::command(async)]
fn setup_install(app: AppHandle, desktop: bool, start_menu: bool) -> Result<(), Fault> {
    let layout = layout(&app)?;
    let source = std::env::current_exe()?;
    hand_over(&app, || {
        // An installed copy in the tray keeps its file busy.
        close_other()?;
        setup::install(&layout, &source, setup::Options { desktop, start_menu }, env!("CARGO_PKG_VERSION"))?;
        // Point any sign-in tasks at a guarded copy of the freshly installed exe.
        // Without the rights there is nothing to move: the tasks need them too.
        if elevation::is_elevated() && (logon::exists() || logon::cleanup_exists() || logon::tray_exists()) {
            let installed = layout.exe();
            let exe = setup::guard(&installed).unwrap_or(installed);
            if let Err(error) = logon::move_to(&exe) {
                eprintln!("the sign-in tasks still start the old copy: {error}");
            }
        }
        setup::launch(&layout).map_err(|e| Fault::new("setup_launch", e))
    })?;
    app.exit(0);
    Ok(())
}

/// Removes the shortcuts and the apps-list entry, leaves the files to be
/// deleted once this program has closed, and closes it.
#[tauri::command(async)]
fn setup_uninstall(app: AppHandle) -> Result<(), Fault> {
    let layout = layout(&app)?;
    close_other()?;
    // The tasks and the guarded copy are removed together, under one prompt for rights.
    logon::remove_on_uninstall(elevation::is_elevated(), setup::guarded_exe());
    setup::uninstall(&layout)?;
    setup::remove_files_after_exit(&layout)?;
    app.exit(0);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Some(code) = cli::run_if_asked() {
        std::process::exit(code);
    }
    // Rights from another account's password: its settings, not this user's,
    // would change. Say so and leave before anything is written.
    if elevation::is_elevated()
        && !elevation::wants_trial()
        && let Some((running, signed_in)) = elevation::other_account()
    {
        elevation::tell(&elevation::other_account_text(&running, &signed_in));
        std::process::exit(0);
    }
    // Real writes need administrator rights and a journal that can be read:
    // without the record of what was changed there is no way back.
    let journal = if elevation::wants_trial() || !elevation::is_elevated() { None } else { Some(Journal::open(&journal_path())) };
    let (backend, journal, problem) = match journal {
        Some(Ok(journal)) => (Mode::Real(WindowsBackend::writable()), journal, None),
        Some(Err(error)) => (Mode::Trial(Overlay::new(WindowsBackend::default())), Journal::default(), Some(error.to_string())),
        None => (Mode::Trial(Overlay::new(WindowsBackend::default())), Journal::default(), None),
    };
    let trial = matches!(backend, Mode::Trial(_));
    let app = App {
        catalog: Catalog::embedded().expect("the built-in catalog is valid"),
        trial,
        backend,
        journal,
        hardware: Some(Hardware::detect()),
    };
    // The run at sign-in opens the window only when Windows turned something back.
    if std::env::args().any(|arg| arg == logon::WATCH_ARG) && app.snapshot().drifted.is_empty() {
        std::process::exit(0);
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(app))
        .manage(Installing(AtomicBool::new(false)))
        .manage(JournalProblem(problem))
        .manage(Mutex::new(None::<update::Available>))
        .manage(Trial(trial))
        .manage(Watching::default())
        .manage(Opening::default())
        .manage(tray::Tray::default())
        .on_menu_event(|app, event| match tray::chosen(event.id().as_ref()) {
            Some(tray::Choice::Open(place)) => open_window(app, place),
            // In the middle of a run the window comes up instead, to show what is going on.
            Some(tray::Choice::Quit) if busy(app) => open_window(app, None),
            Some(tray::Choice::Quit) => app.exit(0),
            None => {}
        })
        .on_window_event(|window, event| {
            // With the tray icon on, closing the window drops it and its web
            // view, unless something is still being written: then it only hides.
            if let WindowEvent::CloseRequested { api, .. } = event
                && tray::on()
                && busy(window.app_handle())
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(|app| {
            let app = app.handle();
            let stage = layout(app).map_or(setup::Stage::App, |layout| opening_stage(&layout));
            if stage == setup::Stage::App {
                if std::env::args().any(|arg| arg == logon::TRAY_ARG) {
                    // Started at sign-in: no window, no prompt, and nothing at all when the tray is off.
                    if !settings::load().tray || instance::running() {
                        std::process::exit(0);
                    }
                    settle_in(app);
                    return Ok(());
                }
                // A copy that runs already comes to the front. Otherwise the app
                // asks for administrator rights at once; setup and removal need none.
                if instance::call(instance::Signal::Show) || start_with_rights() {
                    std::process::exit(0);
                }
                settle_in(app);
            }
            make_window(app, stage)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            preview,
            apply,
            revert,
            usage,
            installed_apps,
            install_apps,
            app_updates,
            update_apps,
            save_profile,
            open_profile,
            open_link,
            open_support,
            setup_state,
            setup_show,
            setup_skip,
            elevate,
            setup_install,
            setup_uninstall,
            startup_items,
            set_startup,
            dns_state,
            set_dns,
            apply_profile_extras,
            pc_health,
            installed_programs,
            uninstall_program,
            defender_state,
            cleanup_scan,
            cleanup_run,
            processes,
            end_processes,
            process_icon,
            file_holders,
            restart_explorer,
            make_usb,
            about,
            set_check_updates,
            set_watch_at_logon,
            set_cleanup_weekly,
            set_tray,
            set_tray_at_logon,
            set_lang,
            opening_place,
            check_update,
            install_update
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_, event| {
            // The last window has closed; with the tray icon on the program stays. Quitting on purpose has a code.
            if let RunEvent::ExitRequested { code: None, api, .. } = event
                && tray::on()
            {
                api.prevent_exit();
            }
        });
}
