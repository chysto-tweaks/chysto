//! Reading the real state of Windows.
//!
//! This backend is read-only on purpose: writing to a real system comes with
//! the first tests in a virtual machine, not before.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_DWORD, REG_EXPAND_SZ, REG_SZ};
use winreg::RegKey;

use crate::backend::SystemBackend;
use crate::model::{Edition, Hive, Protection, RegValue, RestorePoint, StartType, Target, Value};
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

#[derive(Debug, Default)]
pub struct WindowsBackend {
    tasks: Mutex<HashMap<String, (Instant, Option<bool>)>>,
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

impl WindowsBackend {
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
    let root = RegKey::predef(match hive {
        Hive::Hkcu => HKEY_CURRENT_USER,
        Hive::Hklm => HKEY_LOCAL_MACHINE,
    });
    match root.open_subkey(key) {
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
            Target::Appx { package, image } => {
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
        // Switched on together with `write`, after the first runs on a clean VM.
        RestorePoint::Failed("writing to the real system is not enabled yet".to_string())
    }

    fn write(&mut self, target: &Target, _value: &Value) -> Result<(), Error> {
        Err(Error::Backend(format!("this build only reads the system; {target} was not changed")))
    }

    fn windows_build(&self) -> u32 {
        let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        match read_registry(Hive::Hklm, key, "CurrentBuildNumber") {
            Ok(Some(RegValue::String(build))) => build.parse().unwrap_or(0),
            _ => 0,
        }
    }
}
