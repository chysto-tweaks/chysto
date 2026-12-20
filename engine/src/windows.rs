//! The real Windows: reading its state and, when asked to, changing it.
//!
//! `WindowsBackend::default()` only reads: the app uses it in trial mode, under
//! `backend::Overlay`, where writes stay in memory. `WindowsBackend::writable()`
//! changes the system for real. The app uses it when it runs as administrator;
//! the `vm_test` example uses it to check the catalog in a virtual machine.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};

use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_DWORD, REG_EXPAND_SZ, REG_SZ,
};
use winreg::RegKey;

use crate::apps::PackageManager;
use crate::backend::SystemBackend;
use crate::model::{Edition, Hive, Protection, RegValue, RestorePoint, StartType, Target, Usage, Value};
use crate::winget::Winget;
use crate::Error;

const SERVICES: &str = r"SYSTEM\CurrentControlSet\Services";
/// Packages registered for the current user, one subkey per full package name.
const PACKAGES: &str =
    r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
/// Packages kept in the Windows image for every user account, new ones included.
const IMAGE_PACKAGES: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore\Applications";
/// One subkey per registered task, laid out like the task folders.
const TASK_TREE: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache\Tree";
const POWER_SCHEMES: &str = r"SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes";
const WINDOWS_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
/// Where programs register their uninstallers: per user, per machine, and 32-bit per machine.
const UNINSTALL: [(Hive, &str); 3] = [
    (Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
    (Hive::Hklm, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    (Hive::Hklm, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
];
/// Keeps a console window from flashing up when a system tool is run.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Asking about a task starts a process, so an answer is reused for a while.
const TASK_ANSWER_LIFETIME: Duration = Duration::from_secs(15);

/// How long a program's own uninstaller is given to take its entry out of the registry.
const UNINSTALL_WAIT: Duration = Duration::from_secs(180);
/// Where the firmware names the computer; a Hyper-V guest says so here.
const BIOS: &str = r"HARDWARE\DESCRIPTION\System\BIOS";

#[derive(Debug, Default)]
pub struct WindowsBackend {
    tasks: Mutex<HashMap<String, (Instant, Option<bool>)>>,
    /// Off unless the backend was made with [`WindowsBackend::writable`].
    writes: bool,
    /// Windows is asked for a restore point once; later runs reuse its answer.
    restore_point: Option<RestorePoint>,
}

/// Whether this Windows runs as a Hyper-V guest, going by what its firmware reports.
pub fn inside_hyper_v_guest() -> bool {
    let said = |name: &str| match read_registry(Hive::Hklm, BIOS, name) {
        Ok(Some(RegValue::String(text))) => text,
        _ => String::new(),
    };
    said("SystemManufacturer") == "Microsoft Corporation" && said("SystemProductName") == "Virtual Machine"
}

/// Runs a system tool without a window. An error carries the tool's own words.
fn run(mut command: Command) -> Result<String, Error> {
    let name = command.get_program().to_string_lossy().into_owned();
    let output = command.creation_flags(CREATE_NO_WINDOW).output()?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
    if output.status.success() {
        return Ok(text(&output.stdout));
    }
    let said = [text(&output.stderr), text(&output.stdout)]
        .into_iter()
        .find(|words| !words.is_empty())
        .unwrap_or_else(|| output.status.to_string());
    Err(Error::Backend(format!("{name}: {said}")))
}

fn tool(program: &str, args: &[&str]) -> Result<String, Error> {
    let mut command = Command::new(program);
    command.args(args);
    run(command)
}

/// Runs a PowerShell script. Its inputs travel in environment variables and
/// are never pasted into the script text.
fn powershell(script: &str, inputs: &[(&str, &str)]) -> Result<String, Error> {
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    for (name, value) in inputs {
        command.env(name, value);
    }
    run(command)
}

const REMOVE_APPX: &str = "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; \
    Get-AppxPackage -Name $env:CHYSTO_PACKAGE | Remove-AppxPackage; \
    if ($env:CHYSTO_IMAGE -eq '1') { Get-AppxProvisionedPackage -Online | Where-Object DisplayName -eq $env:CHYSTO_PACKAGE | \
    Remove-AppxProvisionedPackage -Online | Out-Null }";

/// Registers the app again from the files Windows still keeps and says `kept`.
/// Says `gone` once Windows has deleted them: it does that when the last user
/// who had the app removes it and the Windows image holds no copy.
const RESTORE_APPX: &str = "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; \
    $kept = Get-AppxPackage -AllUsers -Name $env:CHYSTO_PACKAGE | Where-Object InstallLocation | Select-Object -First 1; \
    if (-not $kept) { 'gone'; return }; \
    Add-AppxPackage -DisableDevelopmentMode -Register (Join-Path $kept.InstallLocation 'AppxManifest.xml'); 'kept'";

/// Brings a removed app back: from its files if Windows kept them, otherwise
/// from the Microsoft Store.
fn restore_appx(package: &str, store: Option<&str>) -> Result<(), Error> {
    if powershell(RESTORE_APPX, &[("CHYSTO_PACKAGE", package)])?.lines().last().map(str::trim) == Some("kept") {
        return Ok(());
    }
    match store {
        // A new Windows ships a winget too old to reach the Store: on a first
        // failure, update App Installer (it carries winget) and try once more.
        Some(id) => {
            let mut winget = Winget;
            winget.install_from_store(id).or_else(|_| {
                winget.update_app_installer()?;
                winget.install_from_store(id)
            })
            .map_err(|error| {
                Error::Backend(format!(
                    "{package}: could not install it from the Microsoft Store ({error}). \
                     Update App Installer in the Microsoft Store and roll back again"
                ))
            })
        }
        None => Err(Error::Backend(format!(
            "{package}: Windows deleted the files of this app and it cannot be installed automatically; \
             look for it in the Microsoft Store"
        ))),
    }
}

const RESTORE_POINT: &str = "$ErrorActionPreference = 'Stop'; \
    Checkpoint-Computer -Description 'CHYSTO' -RestorePointType MODIFY_SETTINGS -WarningVariable said -WarningAction SilentlyContinue; \
    if ($said) { throw ($said -join ' ') }";

fn root(hive: Hive) -> RegKey {
    RegKey::predef(match hive {
        Hive::Hkcu => HKEY_CURRENT_USER,
        Hive::Hklm => HKEY_LOCAL_MACHINE,
    })
}

fn write_registry(hive: Hive, key: &str, name: &str, value: Option<&RegValue>) -> Result<(), Error> {
    match value {
        Some(value) => {
            let (key, _) = root(hive).create_subkey(key)?;
            match value {
                RegValue::Dword(number) => key.set_value(name, number)?,
                RegValue::String(text) => key.set_value(name, text)?,
            }
        }
        None => {
            let Some(key) = open_with(hive, key, KEY_SET_VALUE)? else { return Ok(()) };
            match key.delete_value(name) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
    }
    Ok(())
}

/// The command a program registered to remove itself, the quiet one if it has one.
fn uninstall_command(key: &str) -> Result<Option<String>, Error> {
    for (hive, uninstall) in UNINSTALL {
        let entry = format!(r"{uninstall}\{key}");
        for name in ["QuietUninstallString", "UninstallString"] {
            if let Some(RegValue::String(command)) = read_registry(hive, &entry, name)? {
                return Ok(Some(command));
            }
        }
    }
    Ok(None)
}

/// Whether a package with this name is among the subkeys of `key`.
fn has_package(hive: Hive, key: &str, package: &str) -> Result<bool, Error> {
    let Some(packages) = open(hive, key)? else { return Ok(false) };
    let prefix = format!("{}_", package.to_lowercase());
    Ok(packages.enum_keys().filter_map(Result::ok).any(|name| name.to_lowercase().starts_with(&prefix)))
}

/// What `schtasks /query /xml` says about a task: `false` only when its
/// settings carry `<Enabled>false</Enabled>`. A task enabled by default has no
/// such element.
pub fn task_enabled_in_xml(xml: &str) -> bool {
    let settings = xml.find("<Settings>").and_then(|start| {
        let rest = &xml[start..];
        rest.find("</Settings>").map(|end| &rest[..end])
    });
    !settings.is_some_and(|settings| settings.contains("<Enabled>false</Enabled>"))
}

/// The plans this computer offers, as `powercfg /list` prints them. Laptops
/// with Modern Standby offer Balanced only, whatever the registry holds.
fn offered_plans() -> &'static str {
    static PLANS: OnceLock<String> = OnceLock::new();
    PLANS.get_or_init(|| {
        Command::new("powercfg")
            .arg("/list")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).to_lowercase())
            .unwrap_or_default()
    })
}

/// Where the journal of real writes lives: `%ProgramData%\Chysto\journal.json`.
/// Only administrators can change a file there, and it is the same for every
/// account that elevates to run CHYSTO.
pub fn journal_path() -> std::path::PathBuf {
    let root = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    std::path::Path::new(&root).join("Chysto").join("journal.json")
}

impl WindowsBackend {
    /// A backend that changes the system for real. See the module's note on who may call this.
    pub fn writable() -> Self {
        WindowsBackend { writes: true, ..Default::default() }
    }

    fn write_program(&self, id: &str, key: &str, installed: bool) -> Result<(), Error> {
        if installed {
            return Winget.install(id);
        }
        let Some(command) = uninstall_command(key)? else { return Ok(()) };
        // The registered command is a whole command line, so it goes to cmd as it is.
        let mut cmd = Command::new("cmd.exe");
        cmd.raw_arg(format!("/d /s /c \"{command}\""));
        run(cmd)?;
        // Uninstallers often return before they are done.
        let started = Instant::now();
        while uninstall_command(key)?.is_some() {
            if started.elapsed() > UNINSTALL_WAIT {
                return Err(Error::Backend(format!("{id}: its uninstaller ran but the program is still registered")));
            }
            sleep(Duration::from_secs(2));
        }
        Ok(())
    }

    fn read_task(&self, path: &str) -> Result<Option<bool>, Error> {
        if open(Hive::Hklm, &format!("{TASK_TREE}{path}"))?.is_none() {
            return Ok(None);
        }
        // A task left in the registry without its definition file cannot run:
        // there is nothing to disable.
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        if std::fs::metadata(format!(r"{root}\System32\Tasks{path}")).is_err_and(|e| e.kind() == ErrorKind::NotFound) {
            return Ok(None);
        }
        let mut tasks = self.tasks.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((asked, answer)) = tasks.get(path) {
            if asked.elapsed() < TASK_ANSWER_LIFETIME {
                return Ok(*answer);
            }
        }
        let output = Command::new("schtasks")
            .args(["/query", "/tn", path, "/xml"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()?;
        if !output.status.success() {
            // Windows hides some of its own tasks from a process without administrator rights.
            return Err(Error::Backend(format!("task {path} can be read only with administrator rights")));
        }
        let answer = Some(task_enabled_in_xml(&String::from_utf8_lossy(&output.stdout)));
        tasks.insert(path.to_string(), (Instant::now(), answer));
        Ok(answer)
    }
}

fn open(hive: Hive, key: &str) -> Result<Option<RegKey>, Error> {
    open_with(hive, key, KEY_READ)
}

fn open_with(hive: Hive, key: &str, access: u32) -> Result<Option<RegKey>, Error> {
    match root(hive).open_subkey_with_flags(key, access) {
        Ok(key) => Ok(Some(key)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn read_registry(hive: Hive, key: &str, name: &str) -> Result<Option<RegValue>, Error> {
    let Some(key) = open(hive, key)? else { return Ok(None) };
    let raw = match key.get_raw_value(name) {
        Ok(raw) => raw,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    match raw.vtype {
        REG_DWORD => Ok(Some(RegValue::Dword(key.get_value(name)?))),
        REG_SZ | REG_EXPAND_SZ => Ok(Some(RegValue::String(key.get_value(name)?))),
        other => Err(Error::Backend(format!("{name}: registry type {other:?} is not supported"))),
    }
}

impl SystemBackend for WindowsBackend {
    fn usage(&self) -> Option<Usage> {
        usage()
    }

    fn read(&self, target: &Target) -> Result<Value, Error> {
        match target {
            Target::Registry { hive, key, name } => Ok(Value::Reg(read_registry(*hive, key, name)?)),
            Target::Service { name } => {
                let start = read_registry(Hive::Hklm, &format!(r"{SERVICES}\{name}"), "Start")?;
                Ok(Value::Service(match start {
                    None => None,
                    Some(RegValue::Dword(2)) => Some(StartType::Automatic),
                    Some(RegValue::Dword(3)) => Some(StartType::Manual),
                    Some(RegValue::Dword(4)) => Some(StartType::Disabled),
                    Some(other) => {
                        return Err(Error::Backend(format!("service {name}: unexpected start type {other:?}")))
                    }
                }))
            }
            Target::Appx { package, image, .. } => {
                let present = has_package(Hive::Hkcu, PACKAGES, package)?
                    || (*image && has_package(Hive::Hklm, IMAGE_PACKAGES, package)?);
                Ok(Value::Appx(present))
            }
            Target::RegistryKey { hive, key } => Ok(Value::Key(open(*hive, key)?.is_some())),
            Target::Task { path } => Ok(Value::Task(self.read_task(path)?)),
            Target::Program { key, .. } => {
                for (hive, root) in UNINSTALL {
                    if open(hive, &format!(r"{root}\{key}"))?.is_some() {
                        return Ok(Value::Program(true));
                    }
                }
                Ok(Value::Program(false))
            }
            Target::PowerPlan => match read_registry(Hive::Hklm, POWER_SCHEMES, "ActivePowerScheme")? {
                Some(RegValue::String(plan)) => Ok(Value::PowerPlan(plan.to_lowercase())),
                _ => Err(Error::Backend("the active power plan could not be read".to_string())),
            },
        }
    }

    fn offers(&self, _target: &Target, value: &Value) -> bool {
        match value {
            Value::PowerPlan(plan) => offered_plans().contains(plan.as_str()),
            _ => true,
        }
    }

    fn edition(&self) -> Edition {
        match read_registry(Hive::Hklm, WINDOWS_VERSION, "EditionID") {
            Ok(Some(RegValue::String(id))) => Edition::from_id(&id),
            _ => Edition::Other,
        }
    }

    fn protection(&self) -> Protection {
        let dword = |key: &str, name: &str| match read_registry(Hive::Hklm, key, name) {
            Ok(Some(RegValue::Dword(value))) => Some(value),
            _ => None,
        };
        if dword(r"SOFTWARE\Policies\Microsoft\Windows NT\SystemRestore", "DisableSR") == Some(1) {
            return Protection::Off;
        }
        // Windows keeps 1 here while System Protection is on for the system drive.
        match dword(&format!(r"{WINDOWS_VERSION}\SystemRestore"), "RPSessionInterval") {
            Some(1) => Protection::On,
            Some(0) => Protection::Off,
            _ => Protection::Unknown,
        }
    }

    fn restore_point(&mut self) -> RestorePoint {
        if !self.writes {
            return RestorePoint::Failed("this backend only reads the system".to_string());
        }
        self.restore_point
            .get_or_insert_with(|| match powershell(RESTORE_POINT, &[]) {
                Ok(_) => RestorePoint::Created,
                Err(error) => RestorePoint::Failed(error.to_string()),
            })
            .clone()
    }

    fn write(&mut self, target: &Target, value: &Value) -> Result<(), Error> {
        if !self.writes {
            return Err(Error::Backend(format!("this backend only reads the system; {target} was not changed")));
        }
        match (target, value) {
            (Target::Registry { hive, key, name }, Value::Reg(value)) => {
                write_registry(*hive, key, name, value.as_ref())
            }
            (Target::RegistryKey { hive, key }, Value::Key(true)) => {
                root(*hive).create_subkey(key)?;
                Ok(())
            }
            (Target::RegistryKey { hive, key }, Value::Key(false)) => match root(*hive).delete_subkey(key) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
                _ => Ok(()),
            },
            (Target::Service { name }, Value::Service(Some(start))) => {
                let start = match start {
                    StartType::Disabled => "disabled",
                    StartType::Manual => "demand",
                    // A service that started late keeps starting late.
                    StartType::Automatic => {
                        let delayed = read_registry(Hive::Hklm, &format!(r"{SERVICES}\{name}"), "DelayedAutostart")?;
                        if delayed == Some(RegValue::Dword(1)) {
                            "delayed-auto"
                        } else {
                            "auto"
                        }
                    }
                };
                tool("sc.exe", &["config", name, "start=", start]).map(drop)
            }
            (Target::Appx { package, image, .. }, Value::Appx(false)) => {
                let image = if *image { "1" } else { "0" };
                powershell(REMOVE_APPX, &[("CHYSTO_PACKAGE", package), ("CHYSTO_IMAGE", image)]).map(drop)
            }
            (Target::Appx { package, store, .. }, Value::Appx(true)) => restore_appx(package, store.as_deref()),

            (Target::Task { path }, Value::Task(Some(enabled))) => {
                let switch = if *enabled { "/enable" } else { "/disable" };
                let done = tool("schtasks.exe", &["/change", "/tn", path, switch]).map(drop);
                self.tasks.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(path);
                done
            }
            (Target::PowerPlan, Value::PowerPlan(plan)) => tool("powercfg.exe", &["/setactive", plan]).map(drop),
            (Target::Program { id, key }, Value::Program(installed)) => self.write_program(id, key, *installed),
            (target, value) => Err(Error::Backend(format!("{target} cannot hold {value:?}"))),
        }
    }

    fn windows_build(&self) -> u32 {
        let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        match read_registry(Hive::Hklm, key, "CurrentBuildNumber") {
            Ok(Some(RegValue::String(build))) => build.parse().unwrap_or(0),
            _ => 0,
        }
    }
}

/// Processes, memory in use and space taken on the system drive, right now.
pub fn usage() -> Option<Usage> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    const MB: u64 = 1024 * 1024;
    let mut performance: PERFORMANCE_INFORMATION = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
    performance.cb = size;
    if unsafe { K32GetPerformanceInfo(&mut performance, size) } == 0 {
        return None;
    }
    let mut memory: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    memory.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut memory) } == 0 {
        return None;
    }
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
    let root: Vec<u16> = format!("{drive}\\").encode_utf16().chain(std::iter::once(0)).collect();
    let (mut total, mut free) = (0u64, 0u64);
    if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) } == 0 {
        return None;
    }
    Some(Usage {
        processes: performance.ProcessCount,
        ram_mb: memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys) / MB,
        disk_mb: total.saturating_sub(free) / MB,
        ram_total_mb: memory.ullTotalPhys / MB,
        disk_total_mb: total / MB,
    })
}

/// Seconds since Windows started.
pub fn uptime_secs() -> u64 {
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() / 1000 }
}
