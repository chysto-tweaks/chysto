//! The data model: what a tweak is and what state it can put the system in.

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Hive {
    #[serde(rename = "HKCU")]
    Hkcu,
    #[serde(rename = "HKLM")]
    Hklm,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegValue {
    Dword(u32),
    String(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartType {
    Automatic,
    Manual,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Junk,
    Privacy,
    Ui,
    Perf,
    Expert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Safe,
    Advanced,
    Danger,
}

/// How a tweak can be undone. Shown to the user next to every tweak.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reversibility {
    /// Exact rollback from the journal.
    Reversible,
    /// Rollback means installing the thing again; its data does not come back.
    Reinstallable,
    /// No rollback from the journal. Only a system restore point helps.
    Irreversible,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Localized {
    pub uk: String,
    pub en: String,
}

/// Measured effect of turning a tweak on. Left out until it has been measured.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Impact {
    #[serde(default)]
    pub processes: i32,
    #[serde(default)]
    pub ram_mb: i32,
    #[serde(default)]
    pub disk_mb: i32,
}

/// The kinds of Windows edition that differ in which policies they honour.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edition {
    Home,
    #[default]
    Pro,
    Enterprise,
    Education,
    /// Server and anything else the catalog was not written for.
    Other,
}

impl Edition {
    /// From the `EditionID` Windows keeps in the registry, such as
    /// `Professional`, `CoreSingleLanguage` or `EnterpriseS`.
    pub fn from_id(id: &str) -> Self {
        let id = id.to_ascii_lowercase();
        if id.starts_with("core") {
            Edition::Home
        } else if id.starts_with("professional") {
            Edition::Pro
        } else if id.starts_with("enterprise") || id.starts_with("iotenterprise") {
            Edition::Enterprise
        } else if id.starts_with("education") {
            Edition::Education
        } else {
            Edition::Other
        }
    }
}

/// Why a tweak cannot be turned on here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unavailable {
    /// This Windows build is outside the tweak's range.
    Build,
    /// This edition of Windows ignores what the tweak sets.
    Edition,
    /// The computer does not offer what the tweak would set, such as a power plan.
    Computer,
}

/// Whether Windows can make restore points on this computer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protection {
    On,
    Off,
    #[default]
    Unknown,
}

/// What became of the restore point asked for before the first write of a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestorePoint {
    Created,
    /// Trial mode: nothing reaches the system, so no restore point is made.
    Trial,
    /// Windows did not make one. The reason is in the system's own words.
    Failed(String),
}

/// Which list a startup item comes from. Each list has its own key of
/// approvals under `Explorer\StartupApproved`, the one Task Manager uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupList {
    /// The `Run` key of the hive.
    Run,
    /// The `Run` key 32-bit programs write to (`WOW6432Node`), machine-wide only.
    Run32,
    /// A shortcut in the Startup folder: the user's for HKCU, everyone's for HKLM.
    Folder,
}

/// The two kinds of address a network adapter has DNS servers for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    V4,
    V6,
}

/// A program Windows starts at sign-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupItem {
    pub hive: Hive,
    pub list: StartupList,
    /// The value name in the `Run` key, or the file name in the Startup folder.
    pub name: String,
    /// The command line, or the path of the shortcut.
    pub command: String,
}

impl StartupItem {
    pub fn target(&self) -> Target {
        Target::Startup { hive: self.hive, list: self.list, name: self.name.clone() }
    }
}

/// A network adapter that is connected, with the address families it uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetInterface {
    /// The adapter's GUID, such as `{4D36E972-...}`.
    pub id: String,
    pub name: String,
    pub description: String,
    pub families: Vec<Family>,
}

/// The power plan every Windows has, and the one a plan tweak falls back to.
pub const BALANCED_PLAN: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

/// One thing in the system a tweak reads and writes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Registry { hive: Hive, key: String, name: String },
    /// A registry key itself: whether it exists.
    RegistryKey { hive: Hive, key: String },
    Service { name: String },
    /// A built-in app. With `image` it is also the copy inside the Windows
    /// image, the one new user accounts are given. `store` is its Microsoft
    /// Store id, the only way back once Windows has deleted the app's files.
    Appx {
        package: String,
        #[serde(default)]
        image: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        store: Option<String>,
    },
    /// A scheduled task, by its full path such as `\Microsoft\Windows\Feedback\Siuf\DmClient`.
    Task { path: String },
    /// The active power plan. There is one per system.
    PowerPlan,
    /// A desktop program: `id` is its winget id, `key` the name of its entry
    /// under `...\CurrentVersion\Uninstall` in the registry.
    Program { id: String, key: String },
    /// Whether a startup item may run at sign-in.
    Startup { hive: Hive, list: StartupList, name: String },
    /// The DNS servers of one adapter for one address family.
    Dns { interface: String, family: Family },
    /// What Windows knows about encrypting DNS (DNS over HTTPS) to one server address.
    Doh { server: String },
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Target::Registry { hive, key, name } => {
                let hive = if *hive == Hive::Hkcu { "HKCU" } else { "HKLM" };
                write!(f, "{hive}\\{key}\\{name}")
            }
            Target::RegistryKey { hive, key } => {
                let hive = if *hive == Hive::Hkcu { "HKCU" } else { "HKLM" };
                write!(f, "key {hive}\\{key}")
            }
            Target::Service { name } => write!(f, "service {name}"),
            Target::Appx { package, image: false, .. } => write!(f, "appx {package}"),
            Target::Appx { package, image: true, .. } => write!(f, "appx {package} and its copy in the Windows image"),
            Target::Task { path } => write!(f, "task {path}"),
            Target::PowerPlan => write!(f, "power plan"),
            Target::Program { id, .. } => write!(f, "program {id}"),
            Target::Startup { name, .. } => write!(f, "startup item {name}"),
            Target::Dns { interface, family } => {
                let family = if *family == Family::V4 { "IPv4" } else { "IPv6" };
                write!(f, "{family} DNS of adapter {interface}")
            }
            Target::Doh { server } => write!(f, "DNS over HTTPS for {server}"),
        }
    }
}

/// The state of a [`Target`]. `None` means the value, service or task does not exist.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    Reg(Option<RegValue>),
    /// `true` when the key exists.
    Key(bool),
    Service(Option<StartType>),
    /// `true` when the package is installed, or still sits in the Windows image.
    Appx(bool),
    /// `Some(true)` when the task is enabled.
    Task(Option<bool>),
    /// The GUID of the active plan, in lowercase.
    PowerPlan(String),
    /// `true` when the program is installed.
    Program(bool),
    /// `true` when the startup item may run. An item nobody switched off has
    /// no approval value at all, and that counts as `true`.
    Startup(bool),
    /// The servers set by hand, in order. `None`: the network hands them out (DHCP).
    Dns(Option<Vec<String>>),
    /// `None`: Windows has no DNS over HTTPS entry for the server.
    Doh(Option<DohServer>),
}

/// A DNS over HTTPS entry, as `Get-DnsClientDohServerAddress` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DohServer {
    pub template: String,
    /// Windows encrypts every lookup sent to this server when an adapter uses it.
    pub auto_upgrade: bool,
    /// When encrypting fails, Windows asks the server unencrypted instead of failing.
    pub fallback: bool,
}

impl Value {
    /// A service or task that does not exist. There is nothing to switch off
    /// and nothing to put back, and the engine never writes this value.
    pub fn is_missing(&self) -> bool {
        matches!(self, Value::Service(None) | Value::Task(None))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// Sets a registry value. `off` is the Windows default used when the
    /// journal has no earlier value; leaving it out means "value absent".
    Registry {
        hive: Hive,
        key: String,
        name: String,
        on: RegValue,
        #[serde(default)]
        off: Option<RegValue>,
    },
    /// Changes how a service starts.
    Service { name: String, on: StartType, off: StartType },
    /// Removes a built-in app package. Turning it off installs it again for
    /// this user. With `image` the copy in the Windows image goes too, so new
    /// user accounts do not get the app; turning it off does not put that
    /// copy back. Without `store` the app cannot be installed again once its
    /// files are gone: the Microsoft Store no longer offers it to winget.
    Appx {
        package: String,
        #[serde(default)]
        image: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        store: Option<String>,
    },
    /// Creates a registry key. Turning it off deletes the key, which must be
    /// empty by then: list the key before the values written into it.
    RegistryKey { hive: Hive, key: String },
    /// Disables a scheduled task. Turning it off enables the task again.
    Task { path: String },
    /// Makes a power plan the active one. `off` is the plan to go back to
    /// when the journal has no earlier one; leaving it out means Balanced.
    PowerPlan {
        on: String,
        #[serde(default = "balanced_plan")]
        off: String,
    },
    /// Removes a desktop program with its own uninstaller. Turning it off
    /// installs the program again through winget.
    Program { id: String, key: String },
}

fn balanced_plan() -> String {
    BALANCED_PLAN.to_string()
}

impl Action {
    pub fn target(&self) -> Target {
        match self {
            Action::Registry { hive, key, name, .. } => {
                Target::Registry { hive: *hive, key: key.clone(), name: name.clone() }
            }
            Action::Service { name, .. } => Target::Service { name: name.clone() },
            Action::Appx { package, image, store } => Target::Appx { package: package.clone(), image: *image, store: store.clone() },
            Action::RegistryKey { hive, key } => Target::RegistryKey { hive: *hive, key: key.clone() },
            Action::Task { path } => Target::Task { path: path.clone() },
            Action::PowerPlan { .. } => Target::PowerPlan,
            Action::Program { id, key } => Target::Program { id: id.clone(), key: key.clone() },
        }
    }

    pub fn on_value(&self) -> Value {
        match self {
            Action::Registry { on, .. } => Value::Reg(Some(on.clone())),
            Action::Service { on, .. } => Value::Service(Some(*on)),
            Action::Appx { .. } => Value::Appx(false),
            Action::RegistryKey { .. } => Value::Key(true),
            Action::Task { .. } => Value::Task(Some(false)),
            Action::PowerPlan { on, .. } => Value::PowerPlan(on.to_lowercase()),
            Action::Program { .. } => Value::Program(false),
        }
    }

    pub fn off_value(&self) -> Value {
        match self {
            Action::Registry { off, .. } => Value::Reg(off.clone()),
            Action::Service { off, .. } => Value::Service(Some(*off)),
            Action::Appx { .. } => Value::Appx(true),
            Action::RegistryKey { .. } => Value::Key(false),
            Action::Task { .. } => Value::Task(Some(true)),
            Action::PowerPlan { off, .. } => Value::PowerPlan(off.to_lowercase()),
            Action::Program { .. } => Value::Program(true),
        }
    }

    /// A service or task that does not exist has nothing to disable, so it counts as on.
    pub fn is_on(&self, current: &Value) -> bool {
        *current == self.on_value() || current.is_missing()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tweak {
    pub id: String,
    pub category: Category,
    /// Key of the group the tweak is listed under; the UI owns the label.
    pub group: String,
    pub risk: Risk,
    pub reversibility: Reversibility,
    /// Set only after the tweak was applied and rolled back on a clean VM.
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub reboot: bool,
    #[serde(default)]
    pub min_build: Option<u32>,
    #[serde(default)]
    pub max_build: Option<u32>,
    /// The editions of Windows that honour this tweak. Empty means all of them.
    #[serde(default)]
    pub editions: Vec<Edition>,
    pub title: Localized,
    pub description: Localized,
    #[serde(default)]
    pub impact: Option<Impact>,
    #[serde(default, rename = "action")]
    pub actions: Vec<Action>,
}

impl Tweak {
    pub fn supports_build(&self, build: u32) -> bool {
        self.min_build.is_none_or(|min| build >= min) && self.max_build.is_none_or(|max| build <= max)
    }

    pub fn supports_edition(&self, edition: Edition) -> bool {
        self.editions.is_empty() || self.editions.contains(&edition)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    pub title: Localized,
    pub description: Localized,
    /// Presets with this flag promise that everything in them rolls back exactly.
    #[serde(default)]
    pub reversible_only: bool,
    pub tweaks: Vec<String>,
}

/// What the computer was using at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub processes: u32,
    /// Memory in use, in megabytes.
    pub ram_mb: u64,
    /// Space taken on the system drive, in megabytes.
    pub disk_mb: u64,
    /// Installed memory Windows can use, in megabytes.
    #[serde(default)]
    pub ram_total_mb: u64,
    /// The size of the system drive, in megabytes.
    #[serde(default)]
    pub disk_total_mb: u64,
}

/// One planned or recorded write: what a target held and what it holds after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub target: Target,
    pub before: Value,
    pub after: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TweakState {
    On,
    Off,
    /// Some of the tweak's actions are on, some are not.
    Partial,
}

/// Where a program sits on the Programs page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppCategory {
    Craft,
    Browsers,
    Chat,
    Games,
    Media,
    Creative,
    Tools,
    Hardware,
    Docs,
    Dev,
    Runtimes,
    Cloud,
    Security,
}

/// A program the engine can install through winget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppEntry {
    /// The winget package id in the community source.
    pub id: String,
    pub name: String,
    pub category: AppCategory,
    pub note: Localized,
}

/// A walkthrough for something the engine will not do by itself: the user
/// follows the steps, and a step may open the right page of Windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    pub id: String,
    pub group: String,
    pub title: Localized,
    /// Why this is a walkthrough and not a switch.
    pub summary: Localized,
    #[serde(rename = "step")]
    pub steps: Vec<GuideStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuideStep {
    pub text: Localized,
    #[serde(default)]
    pub link: Option<GuideLink>,
}

/// A page of Windows that a step can open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuideLink {
    pub label: Localized,
    /// An `ms-settings:` or `windowsdefender:` address.
    pub uri: String,
}
