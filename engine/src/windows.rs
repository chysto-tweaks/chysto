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
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_SZ,
};
use winreg::RegKey;

use crate::apps::PackageManager;
use crate::backend::SystemBackend;
use crate::cleanup::{Cleaned, Cleaner, FolderCleaner, Found, Places, Spot};
use crate::model::{
    DohServer, Edition, Family, Hive, NetInterface, Protection, RegValue, RestorePoint, StartType, StartupItem, StartupList, Target,
    Usage, Value,
};
use crate::health::{self, Health};
use crate::programs::{self, Entry as ProgramEntry, InstalledProgram, Root};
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
/// The programs started at sign-in, per hive.
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
/// Whether each startup item may run, as Task Manager switches it.
const STARTUP_APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
/// Where an adapter keeps the DNS servers set by hand, one subkey per adapter GUID.
const TCPIP_INTERFACES: [(Family, &str); 2] = [
    (Family::V4, r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces"),
    (Family::V6, r"SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters\Interfaces"),
];

/// The connected physical adapters, one line each: GUID, name, description, IPv6 bound (True/False).
/// Connected physical adapters. IPv6 counts only when the adapter holds a
/// global address (2000::/3): public IPv6 DNS servers on a network without
/// IPv6 would only make every lookup wait for a server it cannot reach.
const INTERFACES: &str = "$ErrorActionPreference = 'Stop'; [Console]::OutputEncoding = [Text.Encoding]::UTF8; \
    Get-NetAdapter -Physical | Where-Object Status -eq 'Up' | ForEach-Object { \
    $bound = (Get-NetAdapterBinding -Name $_.Name -ComponentID ms_tcpip6 -ErrorAction SilentlyContinue).Enabled; \
    $global = @(Get-NetIPAddress -InterfaceIndex $_.ifIndex -AddressFamily IPv6 -ErrorAction SilentlyContinue | \
        Where-Object { $_.AddressState -eq 'Preferred' -and $_.IPAddress -match '^[23]' }).Count -gt 0; \
    $v6 = $bound -and $global; \
    \"{0}`t{1}`t{2}`t{3}\" -f $_.InterfaceGuid, $_.Name, $_.InterfaceDescription, [bool]$v6 }";

/// Sets one address family's DNS servers of one adapter: by hand when
/// CHYSTO_SERVERS lists them, otherwise back to what the network hands out.
const SET_DNS: &str = "$ErrorActionPreference = 'Stop'; \
    $adapter = Get-NetAdapter | Where-Object InterfaceGuid -eq $env:CHYSTO_GUID | Select-Object -First 1; \
    if (-not $adapter) { throw \"no adapter $env:CHYSTO_GUID\" }; $index = $adapter.ifIndex; $family = $env:CHYSTO_FAMILY; \
    $servers = @($env:CHYSTO_SERVERS -split ',' | Where-Object { $_ }); \
    function Check { if ($LASTEXITCODE) { throw \"netsh failed with $LASTEXITCODE\" } }; \
    if ($servers.Count -eq 0) { netsh interface $family set dnsservers name=$index source=dhcp | Out-Null; Check } \
    else { netsh interface $family set dnsservers name=$index source=static address=$($servers[0]) register=primary validate=no | Out-Null; Check; \
    for ($i = 1; $i -lt $servers.Count; $i++) { netsh interface $family add dnsservers name=$index address=$($servers[$i]) index=$($i + 1) validate=no | Out-Null; Check } }; \
    Clear-DnsClientCache";

/// One server's DNS over HTTPS entry as `template<TAB>AutoUpgrade<TAB>AllowFallbackToUdp`,
/// or nothing when Windows has none.
const READ_DOH: &str = r#"$ErrorActionPreference = 'Stop'; [Console]::OutputEncoding = [Text.Encoding]::UTF8
$e = Get-DnsClientDohServerAddress -ServerAddress $env:CHYSTO_SERVER -ErrorAction SilentlyContinue
if ($e) { "{0}`t{1}`t{2}" -f $e.DohTemplate, $e.AutoUpgrade, $e.AllowFallbackToUdp }"#;

/// Adds, changes or (with an empty CHYSTO_TEMPLATE) removes one server's
/// DNS over HTTPS entry.
const WRITE_DOH: &str = r#"$ErrorActionPreference = 'Stop'
$s = $env:CHYSTO_SERVER; $template = $env:CHYSTO_TEMPLATE
$e = Get-DnsClientDohServerAddress -ServerAddress $s -ErrorAction SilentlyContinue
if (-not $template) { if ($e) { Remove-DnsClientDohServerAddress -ServerAddress $s -Confirm:$false } }
else {
  $up = $env:CHYSTO_UPGRADE -eq '1'; $fallback = $env:CHYSTO_FALLBACK -eq '1'
  if ($e) { Set-DnsClientDohServerAddress -ServerAddress $s -DohTemplate $template -AutoUpgrade $up -AllowFallbackToUdp $fallback | Out-Null }
  else { Add-DnsClientDohServerAddress -ServerAddress $s -DohTemplate $template -AutoUpgrade $up -AllowFallbackToUdp $fallback | Out-Null }
}
Clear-DnsClientCache"#;

fn read_doh(server: &str) -> Result<Option<DohServer>, Error> {
    let text = powershell(READ_DOH, &[("CHYSTO_SERVER", server)])?;
    let line = text.trim();
    if line.is_empty() {
        return Ok(None);
    }
    let parts: Vec<&str> = line.split('\t').collect();
    match parts.as_slice() {
        [template, upgrade, fallback] => Ok(Some(DohServer {
            template: template.to_string(),
            auto_upgrade: upgrade.eq_ignore_ascii_case("true"),
            fallback: fallback.eq_ignore_ascii_case("true"),
        })),
        _ => Err(Error::Backend(format!("unexpected DNS over HTTPS entry for {server}: {line}"))),
    }
}

fn write_doh(server: &str, entry: Option<&DohServer>) -> Result<(), Error> {
    let flag = |on: bool| if on { "1" } else { "0" };
    let (template, upgrade, fallback) = match entry {
        Some(entry) => (entry.template.as_str(), flag(entry.auto_upgrade), flag(entry.fallback)),
        None => ("", "0", "0"),
    };
    powershell(
        WRITE_DOH,
        &[("CHYSTO_SERVER", server), ("CHYSTO_TEMPLATE", template), ("CHYSTO_UPGRADE", upgrade), ("CHYSTO_FALLBACK", fallback)],
    )
    .map(drop)
}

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

/// Battery, disks and problem devices as JSON for [`health::parse`]. Reads
/// only; the battery report is written to a temporary file and deleted.
const HEALTH: &str = r#"$ErrorActionPreference = 'SilentlyContinue'; [Console]::OutputEncoding = [Text.Encoding]::UTF8
$out = [ordered]@{ battery = $null; disks = @(); devices = @() }
$x = Join-Path $env:TEMP ("chysto-battery-" + [guid]::NewGuid().ToString() + ".xml")
powercfg /batteryreport /xml /output $x | Out-Null
if (Test-Path $x) {
  [xml]$report = Get-Content $x -Raw; Remove-Item $x -Force
  $b = @($report.BatteryReport.Batteries.Battery)[0]
  if ($b) { $out.battery = [ordered]@{ name = "$($b.Manufacturer) $($b.Id)"; design = [long]$b.DesignCapacity; full = [long]$b.FullChargeCapacity; cycles = [long]$b.CycleCount } }
}
$out.disks = @(Get-PhysicalDisk | ForEach-Object {
  $r = $_ | Get-StorageReliabilityCounter
  [ordered]@{ name = $_.FriendlyName; media = "$($_.MediaType)"; bus = "$($_.BusType)"; size = [long]$_.Size; health = "$($_.HealthStatus)"; wear = $r.Wear; temperature = $r.Temperature; hours = $r.PowerOnHours }
})
$out.devices = @(Get-PnpDevice -PresentOnly | Where-Object { [int]$_.ConfigManagerErrorCode -ne 0 } | ForEach-Object {
  [ordered]@{ name = $_.FriendlyName; class = $_.Class; code = [int]$_.ConfigManagerErrorCode }
})
$out | ConvertTo-Json -Depth 4 -Compress"#;

/// How the computer is doing. Takes a few seconds.
pub fn health() -> Result<Health, Error> {
    health::parse(&powershell(HEALTH, &[])?)
}

/// What Microsoft Defender reports about itself. A field is `None` when it
/// could not be read: Defender missing, or another antivirus in charge.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct DefenderState {
    pub tamper_protection: Option<bool>,
    pub real_time: Option<bool>,
}

const DEFENDER: &str = "$ErrorActionPreference = 'Stop'; \
    $s = Get-MpComputerStatus; \
    @{ tamper = [bool]$s.IsTamperProtected; realtime = [bool]$s.RealTimeProtectionEnabled } | ConvertTo-Json -Compress";

/// Reads Microsoft Defender's own status. An empty state when it cannot be read.
pub fn defender_state() -> DefenderState {
    #[derive(serde::Deserialize)]
    struct Raw {
        tamper: Option<bool>,
        realtime: Option<bool>,
    }
    match powershell(DEFENDER, &[]).ok().and_then(|text| serde_json::from_str::<Raw>(text.trim()).ok()) {
        Some(raw) => DefenderState { tamper_protection: raw.tamper, real_time: raw.realtime },
        None => DefenderState::default(),
    }
}

/// The values of an uninstall entry that say what it is.
const PROGRAM_VALUES: [&str; 10] = [
    "DisplayName",
    "UninstallString",
    "QuietUninstallString",
    "SystemComponent",
    "NoRemove",
    "ParentKeyName",
    "ReleaseType",
    "Publisher",
    "DisplayVersion",
    "EstimatedSize",
];

fn program_entry(root: Root, key: &str) -> Result<Option<ProgramEntry>, Error> {
    let path = format!(r"{}\{key}", root.key());
    if open(root.hive(), &path)?.is_none() {
        return Ok(None);
    }
    let mut entry = ProgramEntry { key: key.to_string(), values: HashMap::new() };
    for name in PROGRAM_VALUES {
        let text = match read_registry(root.hive(), &path, name) {
            Ok(Some(RegValue::String(text))) => text,
            Ok(Some(RegValue::Dword(number))) => number.to_string(),
            _ => continue,
        };
        entry.values.insert(name.to_string(), text);
    }
    Ok(Some(entry))
}

/// The programs on this computer a person can remove, as Settings lists them.
pub fn installed_programs() -> Vec<InstalledProgram> {
    let mut entries = Vec::new();
    for root in Root::ALL {
        let Ok(Some(uninstall)) = open(root.hive(), root.key()) else { continue };
        for key in uninstall.enum_keys().filter_map(Result::ok) {
            if let Ok(Some(entry)) = program_entry(root, &key) {
                entries.push((root, entry));
            }
        }
    }
    programs::listed(entries)
}

/// Runs a listed program's own uninstaller and waits until its entry is gone.
/// Only a program [`installed_programs`] lists can be removed.
pub fn uninstall_program(root: Root, key: &str) -> Result<(), Error> {
    let listed = installed_programs().into_iter().any(|program| program.root == root && program.key == key);
    let entry = program_entry(root, key)?.filter(|_| listed);
    let Some(entry) = entry else { return Err(Error::Backend(format!("there is no program {key} to remove"))) };
    let Some(command) = programs::uninstall_command(&entry) else {
        return Err(Error::Backend(format!("{key} registered no uninstaller")));
    };
    // The registered command is a whole command line, so it goes to cmd as it is.
    let mut cmd = Command::new("cmd.exe");
    cmd.raw_arg(format!("/d /s /c \"{command}\""));
    // Only cmd's own console stays hidden: an uninstaller that asks questions still shows its window.
    cmd.creation_flags(CREATE_NO_WINDOW).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status()?;
    let started = Instant::now();
    while program_entry(root, key)?.is_some() {
        if started.elapsed() > UNINSTALL_WAIT {
            return Err(Error::Backend(format!("{key}: the uninstaller ran but the program is still registered")));
        }
        sleep(Duration::from_secs(2));
    }
    Ok(())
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

/// The approvals key and the value's place in it for one startup item.
fn approved_key(list: StartupList) -> String {
    let name = match list {
        StartupList::Run => "Run",
        StartupList::Run32 => "Run32",
        StartupList::Folder => "StartupFolder",
    };
    format!(r"{STARTUP_APPROVED}\{name}")
}

/// The Startup folder of a hive: the user's own for HKCU, everyone's for HKLM.
fn startup_folder(hive: Hive) -> Option<std::path::PathBuf> {
    let (variable, rest) = match hive {
        Hive::Hkcu => ("APPDATA", r"Microsoft\Windows\Start Menu\Programs\Startup"),
        Hive::Hklm => ("ProgramData", r"Microsoft\Windows\Start Menu\Programs\StartUp"),
    };
    std::env::var_os(variable).map(|root| std::path::Path::new(&root).join(rest))
}

/// Whether a startup item may run. The first byte of its approval is even
/// when it may; no approval at all means nobody switched it off.
fn read_startup(hive: Hive, list: StartupList, name: &str) -> Result<bool, Error> {
    let Some(key) = open(hive, &approved_key(list))? else { return Ok(true) };
    match key.get_raw_value(name) {
        Ok(raw) => Ok(raw.bytes.first().is_none_or(|byte| byte % 2 == 0)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error.into()),
    }
}

/// Writes the approval as Task Manager does: 02 to let it run, 03 and the
/// time of the change to keep it from running.
fn write_startup(hive: Hive, list: StartupList, name: &str, enabled: bool) -> Result<(), Error> {
    let mut bytes = vec![0u8; 12];
    if enabled {
        bytes[0] = 2;
    } else {
        bytes[0] = 3;
        // A FILETIME: hundreds of nanoseconds since 1601.
        let since_1601 = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64 / 100)
            + 116_444_736_000_000_000;
        bytes[4..].copy_from_slice(&since_1601.to_le_bytes());
    }
    let (key, _) = root(hive).create_subkey(approved_key(list))?;
    key.set_raw_value(name, &winreg::RegValue { bytes: bytes.into(), vtype: REG_BINARY })?;
    Ok(())
}

/// Every startup item in the Run keys and the Startup folders.
pub fn startup_items() -> Vec<StartupItem> {
    let mut items = Vec::new();
    for (hive, list, key) in [
        (Hive::Hkcu, StartupList::Run, RUN),
        (Hive::Hklm, StartupList::Run, RUN),
        (Hive::Hklm, StartupList::Run32, RUN32),
    ] {
        let Ok(Some(run)) = open(hive, key) else { continue };
        for name in run.enum_values().filter_map(Result::ok).map(|(name, _)| name) {
            if let Ok(command) = run.get_value::<String, _>(&name) {
                items.push(StartupItem { hive, list, name, command });
            }
        }
    }
    for hive in [Hive::Hkcu, Hive::Hklm] {
        let Some(folder) = startup_folder(hive) else { continue };
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.eq_ignore_ascii_case("desktop.ini") || !entry.path().is_file() {
                continue;
            }
            items.push(StartupItem { hive, list: StartupList::Folder, command: entry.path().display().to_string(), name });
        }
    }
    items
}

/// The DNS servers an adapter has set by hand for one family; `None` when it
/// takes them from the network.
fn read_dns(interface: &str, family: Family) -> Result<Option<Vec<String>>, Error> {
    let (_, key) = TCPIP_INTERFACES.iter().find(|(f, _)| *f == family).expect("both families are listed");
    let servers = match read_registry(Hive::Hklm, &format!(r"{key}\{interface}"), "NameServer")? {
        Some(RegValue::String(text)) => {
            text.split([',', ' ']).filter(|server| !server.is_empty()).map(str::to_string).collect::<Vec<_>>()
        }
        _ => Vec::new(),
    };
    Ok((!servers.is_empty()).then_some(servers))
}

/// The connected physical network adapters.
pub fn interfaces() -> Vec<NetInterface> {
    let Ok(text) = powershell(INTERFACES, &[]) else { return Vec::new() };
    text.lines()
        .filter_map(|line| {
            let mut parts = line.trim_end().split('\t');
            let (id, name, description, v6) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            let mut families = vec![Family::V4];
            if v6.eq_ignore_ascii_case("true") {
                families.push(Family::V6);
            }
            Some(NetInterface { id: id.to_string(), name: name.to_string(), description: description.to_string(), families })
        })
        .collect()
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

    fn startup_items(&self) -> Vec<StartupItem> {
        startup_items()
    }

    fn interfaces(&self) -> Vec<NetInterface> {
        interfaces()
    }

    fn read(&self, target: &Target) -> Result<Value, Error> {
        match target {
            Target::Startup { hive, list, name } => Ok(Value::Startup(read_startup(*hive, *list, name)?)),
            Target::Dns { interface, family } => Ok(Value::Dns(read_dns(interface, *family)?)),
            Target::Doh { server } => Ok(Value::Doh(read_doh(server)?)),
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
            (Target::Startup { hive, list, name }, Value::Startup(enabled)) => {
                write_startup(*hive, *list, name, *enabled)
            }
            (Target::Dns { interface, family }, Value::Dns(servers)) => {
                let family = if *family == Family::V4 { "ipv4" } else { "ipv6" };
                let servers = servers.as_deref().unwrap_or_default().join(",");
                powershell(SET_DNS, &[("CHYSTO_GUID", interface), ("CHYSTO_FAMILY", family), ("CHYSTO_SERVERS", &servers)])
                    .map(drop)
            }
            (Target::Doh { server }, Value::Doh(entry)) => write_doh(server, entry.as_ref()),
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

/// Reads `%NAME%` from the environment as a path, or the fallback.
fn env_path(name: &str, fallback: &str) -> std::path::PathBuf {
    std::env::var_os(name).map_or_else(|| fallback.into(), Into::into)
}

/// The cleanup of the real Windows.
#[derive(Debug, Default)]
pub struct WindowsCleaner;

impl WindowsCleaner {
    fn folders() -> FolderCleaner {
        let windows = env_path("SystemRoot", r"C:\Windows");
        let local = env_path("LOCALAPPDATA", "");
        let data = env_path("ProgramData", r"C:\ProgramData");
        let wer = data.join(r"Microsoft\Windows\WER");
        let places: Vec<(Spot, Places)> = vec![
            (Spot::Temp, vec![(std::env::temp_dir(), None), (windows.join("Temp"), None)]),
            (Spot::UpdateCache, vec![(windows.join(r"SoftwareDistribution\Download"), None)]),
            (Spot::Thumbnails, vec![(local.join(r"Microsoft\Windows\Explorer"), Some("thumbcache_"))]),
            (
                Spot::CrashReports,
                vec![
                    (wer.join("ReportArchive"), None),
                    (wer.join("ReportQueue"), None),
                    (local.join("CrashDumps"), None),
                    (windows.join("Minidump"), None),
                ],
            ),
        ];
        FolderCleaner { places, min_age: crate::cleanup::MIN_AGE }
    }

    fn windows_old() -> std::path::PathBuf {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
        std::path::PathBuf::from(format!(r"{drive}\Windows.old"))
    }
}

fn recycle_bin() -> Option<(u64, u64)> {
    use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
    let mut info: SHQUERYRBINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
    (unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) } >= 0).then(|| (info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64))
}

fn empty_recycle_bin() -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND};
    let result = unsafe {
        SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND)
    };
    // An empty bin answers with an error code of its own; that is no failure.
    if result >= 0 || result == 0x8000FFFFu32 as i32 { Ok(()) } else { Err(format!("Windows answered 0x{result:08X}")) }
}

fn delivery_optimization_size() -> u64 {
    powershell("(Get-DeliveryOptimizationPerfSnap).CacheSizeBytes", &[]).ok().and_then(|text| text.trim().parse().ok()).unwrap_or(0)
}

impl Cleaner for WindowsCleaner {
    fn scan(&self) -> Vec<Found> {
        let mut found = Self::folders().scan();
        found.push(Found { spot: Spot::DeliveryOptimization, bytes: delivery_optimization_size(), files: 0 });
        let (bytes, files) = recycle_bin().unwrap_or((0, 0));
        found.push(Found { spot: Spot::RecycleBin, bytes, files });
        let old = Self::windows_old();
        if old.exists() {
            let (bytes, files) = crate::cleanup::measure(&old, None, std::time::Duration::ZERO);
            found.push(Found { spot: Spot::WindowsOld, bytes, files });
        }
        found
    }

    fn clean(&mut self, spots: &[Spot]) -> Vec<Cleaned> {
        let mut done = Self::folders().clean(spots);
        let failed = |spot, error: String| Cleaned { spot, freed: 0, skipped: 0, error: Some(error) };
        if spots.contains(&Spot::DeliveryOptimization) {
            let before = delivery_optimization_size();
            done.push(match powershell("Delete-DeliveryOptimizationCache -Force", &[]) {
                Ok(_) => Cleaned {
                    spot: Spot::DeliveryOptimization,
                    freed: before.saturating_sub(delivery_optimization_size()),
                    skipped: 0,
                    error: None,
                },
                Err(error) => failed(Spot::DeliveryOptimization, error.to_string()),
            });
        }
        if spots.contains(&Spot::RecycleBin) {
            let (bytes, _) = recycle_bin().unwrap_or((0, 0));
            done.push(match empty_recycle_bin() {
                Ok(()) => Cleaned { spot: Spot::RecycleBin, freed: bytes, skipped: 0, error: None },
                Err(error) => failed(Spot::RecycleBin, error),
            });
        }
        let old = Self::windows_old();
        if spots.contains(&Spot::WindowsOld) && old.exists() {
            // Windows.old belongs to the system and TrustedInstaller: take it
            // over for the Administrators group first, then delete it.
            let path = old.display().to_string();
            let taken = tool("takeown.exe", &["/F", &path, "/R", "/A", "/D", "Y"])
                .and_then(|_| tool("icacls.exe", &[&path, "/grant", "*S-1-5-32-544:F", "/T", "/C", "/Q"]));
            done.push(match taken {
                Ok(_) => {
                    let (freed, skipped) = crate::cleanup::empty(&old, None, std::time::Duration::ZERO);
                    let _ = std::fs::remove_dir(&old);
                    Cleaned { spot: Spot::WindowsOld, freed, skipped, error: None }
                }
                Err(error) => failed(Spot::WindowsOld, error.to_string()),
            });
        }
        done
    }
}