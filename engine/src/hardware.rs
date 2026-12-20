//! What the computer is made of, and which preset suits it.
//!
//! Reading the hardware changes nothing on the system. The recommendation is
//! a plain rule on purpose, so its reason can be shown next to it.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gpu {
    /// The adapter's name, shortened for display.
    pub name: String,
    /// Dedicated video memory in gigabytes, when the driver reports it.
    pub memory_gb: Option<u32>,
    /// A separate graphics card, as far as the name tells.
    pub discrete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hardware {
    /// The processor's name, shortened for display.
    pub cpu: String,
    /// Installed memory in gigabytes.
    pub ram_gb: u32,
    pub gpus: Vec<Gpu>,
    /// The computer has a battery.
    pub laptop: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// 8 GB of memory or less.
    LowMemory,
    /// There is a separate graphics card.
    DiscreteGpu,
    /// Neither of the above.
    General,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recommendation {
    /// A preset id from the catalog.
    pub preset: String,
    pub reason: Reason,
}

/// Memory comes first: with 8 GB or less, freeing it matters more than
/// anything a graphics card adds.
pub fn recommend(hardware: &Hardware) -> Recommendation {
    let (preset, reason) = if hardware.ram_gb <= 8 {
        ("lowend", Reason::LowMemory)
    } else if hardware.gpus.iter().any(|gpu| gpu.discrete) {
        ("gamer", Reason::DiscreteGpu)
    } else {
        ("work", Reason::General)
    };
    Recommendation { preset: preset.to_string(), reason }
}

/// Removes the noise from a name: trademark signs, clock speed, core count.
fn tidy(name: &str, noise: &[&str]) -> String {
    let mut text = name.replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
    if let Some(at) = text.find('@') {
        text.truncate(at);
    }
    for word in noise {
        text = text.replace(word, " ");
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn short_cpu(name: &str) -> String {
    let text = tidy(name, &[" CPU", " Processor", " with Radeon Graphics"]);
    // "AMD Ryzen 7 5800X 8-Core" and "Ryzen 7 7840HS w/ Radeon 780M Graphics".
    let text = text.split(" w/ ").next().unwrap_or_default();
    text.split_whitespace().filter(|word| !word.ends_with("-Core")).collect::<Vec<_>>().join(" ")
}

pub fn short_gpu(name: &str) -> String {
    let text = tidy(name, &[]);
    let text = text.strip_prefix("NVIDIA ").unwrap_or(&text);
    let text = text.strip_suffix(" GPU").unwrap_or(text);
    text.strip_suffix(" Graphics").unwrap_or(text).to_string()
}

/// Whether a display adapter is a separate graphics card, judged by its name.
/// Integrated adapters share the vendors' names, so the series decides.
pub fn is_discrete(name: &str) -> bool {
    let name = tidy(name, &[]).to_ascii_uppercase();
    let has = |part: &str| name.contains(part);
    // Intel's separate cards are "Arc A770" or "Arc B580"; plain "Arc Graphics" is integrated.
    let arc_card = name.split("ARC ").nth(1).is_some_and(|rest| {
        let mut chars = rest.chars();
        matches!(chars.next(), Some('A' | 'B')) && chars.next().is_some_and(|c| c.is_ascii_digit())
    });
    has("NVIDIA") || has("GEFORCE") || has("QUADRO") || has("RADEON RX") || has("RADEON PRO") || arc_card
}

/// Adapters that are software, not hardware: remote desktop and screen sharing drivers.
pub fn is_virtual(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["BASIC DISPLAY", "BASIC RENDER", "VIRTUAL", "REMOTE", "PARSEC", "IDD", "MIRROR", "CITRIX", "DISPLAYLINK"]
        .iter()
        .any(|part| name.contains(part))
}

impl Hardware {
    /// A made-up computer for the browser preview and for tests.
    pub fn example() -> Self {
        Hardware {
            cpu: short_cpu("AMD Ryzen 7 7800X3D 8-Core Processor"),
            ram_gb: 32,
            gpus: vec![Gpu { name: short_gpu("NVIDIA GeForce RTX 4070 SUPER"), memory_gb: Some(12), discrete: true }],
            laptop: false,
        }
    }
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::SystemInformation::{
        GetPhysicallyInstalledSystemMemory, GlobalMemoryStatusEx, MEMORYSTATUSEX,
    };
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    use super::{is_discrete, is_virtual, short_cpu, short_gpu, Gpu, Hardware};

    const CPU: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    /// The device class of display adapters, one numbered subkey per adapter.
    const DISPLAY: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    const GIB: u64 = 1024 * 1024 * 1024;

    fn cpu() -> String {
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(CPU)
            .and_then(|key| key.get_value::<String, _>("ProcessorNameString"))
            .map(|name| short_cpu(&name))
            .unwrap_or_default()
    }

    fn ram_gb() -> u32 {
        let mut kilobytes = 0u64;
        // SAFETY: the function writes one u64 through the pointer it is given.
        if unsafe { GetPhysicallyInstalledSystemMemory(&mut kilobytes) } != 0 && kilobytes > 0 {
            return (kilobytes as f64 / (1024.0 * 1024.0)).round() as u32;
        }
        // Virtual machines do not report installed memory; what Windows can use is close enough.
        let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..unsafe { std::mem::zeroed() } };
        // SAFETY: `status` is a valid MEMORYSTATUSEX with its length set.
        if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
            return (status.ullTotalPhys as f64 / GIB as f64).ceil() as u32;
        }
        0
    }

    fn gpus() -> Vec<Gpu> {
        let Ok(class) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(DISPLAY) else { return Vec::new() };
        let mut gpus: Vec<Gpu> = Vec::new();
        for id in class.enum_keys().filter_map(Result::ok).filter(|id| id.chars().all(|c| c.is_ascii_digit())) {
            let Ok(adapter) = class.open_subkey(&id) else { continue };
            let Ok(full) = adapter.get_value::<String, _>("DriverDesc") else { continue };
            if is_virtual(&full) {
                continue;
            }
            let name = short_gpu(&full);
            if gpus.iter().any(|gpu| gpu.name == name) {
                continue;
            }
            let memory_gb = adapter
                .get_value::<u64, _>("HardwareInformation.qwMemorySize")
                .ok()
                .filter(|bytes| *bytes >= GIB)
                .map(|bytes| (bytes as f64 / GIB as f64).round() as u32);
            gpus.push(Gpu { name, memory_gb, discrete: is_discrete(&full) });
        }
        // The card that draws the games first.
        gpus.sort_by_key(|gpu| !gpu.discrete);
        gpus
    }

    fn has_battery() -> bool {
        const NO_BATTERY: u8 = 128;
        const UNKNOWN: u8 = 255;
        // SAFETY: the struct is plain bytes and integers, valid when zeroed.
        let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        // SAFETY: the function fills the struct it is given.
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return false;
        }
        status.BatteryFlag != UNKNOWN && status.BatteryFlag & NO_BATTERY == 0
    }

    impl Hardware {
        /// Reads the hardware of this computer. Changes nothing.
        pub fn detect() -> Self {
            Hardware { cpu: cpu(), ram_gb: ram_gb(), gpus: gpus(), laptop: has_battery() }
        }
    }
}
