//! How the computer is doing: battery wear, disk health and devices that
//! Windows could not start. Read only: nothing here changes the system.

use serde::{Deserialize, Serialize};

use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Health {
    /// `None` on a computer without a battery.
    pub battery: Option<Battery>,
    pub disks: Vec<Disk>,
    /// Devices Windows reports a problem with; switched-off ones are not listed.
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Battery {
    pub name: String,
    /// What the battery held new, in mWh.
    pub design_mwh: u64,
    /// What it holds now when charged full, in mWh.
    pub full_mwh: u64,
    pub cycles: Option<u64>,
    /// Full charge against design, in percent, never above 100.
    pub health_pct: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiskKind {
    Ssd,
    Hdd,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiskHealth {
    Healthy,
    Warning,
    Unhealthy,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Disk {
    pub name: String,
    pub kind: DiskKind,
    /// NVMe, SATA, USB and so on, as Windows names it.
    pub bus: String,
    pub size_gb: u64,
    pub health: DiskHealth,
    /// How much of its rated writes an SSD has used, in percent. Read with administrator rights only.
    pub wear_pct: Option<u8>,
    pub temperature_c: Option<u32>,
    pub hours: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Device {
    pub name: String,
    pub class: String,
    /// The Device Manager problem code.
    pub code: u32,
    /// Code 28: Windows has no driver for it.
    pub no_driver: bool,
}

/// What the PowerShell script in `windows` prints, before it is tidied.
#[derive(Debug, Deserialize)]
struct Raw {
    battery: Option<RawBattery>,
    #[serde(default)]
    disks: Vec<RawDisk>,
    #[serde(default)]
    devices: Vec<RawDevice>,
}

#[derive(Debug, Deserialize)]
struct RawBattery {
    name: Option<String>,
    design: Option<u64>,
    full: Option<u64>,
    cycles: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RawDisk {
    name: Option<String>,
    media: Option<String>,
    bus: Option<String>,
    size: Option<u64>,
    health: Option<String>,
    wear: Option<u64>,
    temperature: Option<u64>,
    hours: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RawDevice {
    name: Option<String>,
    class: Option<String>,
    code: Option<u32>,
}

/// Device Manager's code for a device without a driver.
const NO_DRIVER: u32 = 28;
/// Device Manager's code for a device someone switched off.
const DISABLED: u32 = 22;

/// Reads what the script printed.
pub fn parse(json: &str) -> Result<Health, Error> {
    let raw: Raw = serde_json::from_str(json.trim()).map_err(|error| Error::Backend(format!("PC health: {error}")))?;
    let battery = raw.battery.and_then(|b| {
        let (design, full) = (b.design.filter(|d| *d > 0)?, b.full?);
        Some(Battery {
            name: b.name.unwrap_or_default().trim().to_string(),
            design_mwh: design,
            full_mwh: full,
            cycles: b.cycles.filter(|c| *c > 0),
            health_pct: (full.saturating_mul(100) / design).min(100) as u8,
        })
    });
    let disks = raw
        .disks
        .into_iter()
        .map(|d| Disk {
            name: d.name.unwrap_or_default().trim().to_string(),
            kind: match d.media.as_deref() {
                Some("SSD") => DiskKind::Ssd,
                Some("HDD") => DiskKind::Hdd,
                _ => DiskKind::Unknown,
            },
            bus: d.bus.unwrap_or_default(),
            // In the units Explorer shows: 1 GB = 1024³ bytes.
            size_gb: d.size.unwrap_or(0) / (1 << 30),
            health: match d.health.as_deref() {
                Some("Healthy") => DiskHealth::Healthy,
                Some("Warning") => DiskHealth::Warning,
                Some("Unhealthy") => DiskHealth::Unhealthy,
                _ => DiskHealth::Unknown,
            },
            wear_pct: d.wear.map(|w| w.min(100) as u8),
            // A sensor that answers 0 °C is not reporting.
            temperature_c: d.temperature.filter(|t| *t > 0).map(|t| t as u32),
            hours: d.hours.filter(|h| *h > 0),
        })
        .collect();
    let mut devices: Vec<Device> = raw
        .devices
        .into_iter()
        .filter_map(|d| {
            let code = d.code?;
            (code != 0 && code != DISABLED).then(|| Device {
                name: d.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "?".to_string()),
                class: d.class.unwrap_or_default(),
                code,
                no_driver: code == NO_DRIVER,
            })
        })
        .collect();
    devices.sort_by(|a, b| b.no_driver.cmp(&a.no_driver).then_with(|| a.name.cmp(&b.name)));
    Ok(Health { battery, disks, devices })
}
