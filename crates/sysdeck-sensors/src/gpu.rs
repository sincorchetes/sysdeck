//! The graphics cards, told apart by their place on the PCI bus.
//!
//! A machine can have several (an integrated one and a discrete one, or two discrete ones),
//! and what a driver puts in `/sys` for each lives in more than one place: the card in
//! `class/drm`, its sensors in `class/hwmon`. Every one of those links back to the PCI device
//! it belongs to, so that is what ties them together: the address (`0000:03:00.0`), the
//! vendor and the driver. A card whose driver is not loaded has no files to read, and is
//! simply not shown.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use crate::{
    model::{Kind, Sensor, clean},
    sysfs::{number, word},
};

/// Most PCI devices looked at.
const MAX_PCI: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vendor {
    Amd,
    Intel,
    Nvidia,
    Other(u16),
}

impl Vendor {
    fn from_id(id: u16) -> Self {
        match id {
            0x1002 => Vendor::Amd,
            0x8086 => Vendor::Intel,
            0x10de => Vendor::Nvidia,
            other => Vendor::Other(other),
        }
    }

    pub fn name(self) -> String {
        match self {
            Vendor::Amd => "AMD".into(),
            Vendor::Intel => "Intel".into(),
            Vendor::Nvidia => "NVIDIA".into(),
            Vendor::Other(id) => format!("{id:04x}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    /// Where it is on the bus: `0000:03:00.0`.
    pub pci: String,
    pub vendor: Vendor,
    pub driver: Option<String>,
    /// The `cardN` of `class/drm`, when the driver made one.
    pub card: Option<String>,
}

impl Gpu {
    /// What the sensors of this card are grouped under.
    pub fn label(&self) -> String {
        let driver = self
            .driver
            .as_deref()
            .map_or(String::new(), |d| format!(" ({d})"));
        clean(
            &format!("{} GPU {}{driver}", self.vendor.name(), self.pci),
            48,
        )
    }
}

/// A hexadecimal id in a file of `/sys`: `0x1002`.
fn hex(path: &Path) -> Option<u32> {
    u32::from_str_radix(word(path)?.strip_prefix("0x")?, 16).ok()
}

/// A PCI address: `dddd:bb:ss.f`, the one thing checked before it is used as a name.
fn is_pci_address(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 12
        && bytes[4] == b':'
        && bytes[7] == b':'
        && bytes[10] == b'.'
        && text
            .chars()
            .enumerate()
            .all(|(i, c)| matches!(i, 4 | 7 | 10) || c.is_ascii_hexdigit())
}

/// The last step of what a link points to: the PCI address a `device` link names.
fn target_name(link: &Path) -> Option<String> {
    fs::read_link(link)
        .ok()?
        .file_name()?
        .to_str()
        .map(str::to_owned)
}

/// The graphics cards of the machine, in the order of their address.
pub fn detect(root: &Path) -> Vec<Gpu> {
    let Ok(entries) = fs::read_dir(root.join("bus/pci/devices")) else {
        return vec![];
    };
    let mut found: Vec<Gpu> = entries
        .flatten()
        .take(MAX_PCI)
        .filter_map(|entry| {
            let pci = entry
                .file_name()
                .into_string()
                .ok()
                .filter(|n| is_pci_address(n))?;
            let dir = entry.path();
            // The class 0x03 is every kind of display controller: VGA, 3D, other.
            let class = hex(&dir.join("class"))?;
            (class >> 16 == 0x03).then_some(())?;
            Some(Gpu {
                vendor: Vendor::from_id(u16::try_from(hex(&dir.join("vendor"))?).ok()?),
                driver: target_name(&dir.join("driver")).map(|d| clean(&d, 24)),
                card: card_of(root, &pci),
                pci,
            })
        })
        .collect();
    found.sort_by(|a, b| a.pci.cmp(&b.pci));
    found
}

/// The `cardN` whose `device` link names this PCI address.
fn card_of(root: &Path, pci: &str) -> Option<String> {
    fs::read_dir(root.join("class/drm"))
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| {
            name.strip_prefix("card")
                .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
        })
        .find(|name| {
            target_name(&root.join("class/drm").join(name).join("device")).as_deref() == Some(pci)
        })
}

/// Whether the driver has put the card to sleep (runtime power management, which is what a
/// laptop does with its discrete card when nothing draws on it). Asking such a card for a
/// temperature or a clock wakes it, and keeps it from ever sleeping while the panel is open,
/// so its sensors are not read; this file is the one thing that can be read without waking it.
pub fn is_asleep(root: &Path, gpu: &Gpu) -> bool {
    let status = root
        .join("bus/pci/devices")
        .join(&gpu.pci)
        .join("power/runtime_status");
    matches!(word(&status).as_deref(), Some("suspended" | "suspending"))
}

/// The hwmon folders that belong to a card, by name, with the label the card gives them.
pub fn hwmon_owners(root: &Path, gpus: &[Gpu]) -> HashMap<String, String> {
    let mut owners = HashMap::new();
    let Ok(entries) = fs::read_dir(root.join("class/hwmon")) else {
        return owners;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(pci) = target_name(&entry.path().join("device")) else {
            continue;
        };
        if let Some(gpu) = gpus.iter().find(|g| g.pci == pci) {
            owners.insert(name, gpu.label());
        }
    }
    owners
}

fn sensor(gpu: &Gpu, id: &str, label: &str, kind: Kind, value: f64) -> Sensor {
    Sensor {
        id: format!("gpu/{}/{id}", gpu.pci),
        chip: gpu.label(),
        label: label.into(),
        kind,
        value,
        high: None,
        critical: None,
    }
}

/// What the drivers give for a card besides hwmon: how busy it is, its memory, its clocks.
pub fn sensors(root: &Path, gpu: &Gpu) -> Vec<Sensor> {
    let mut found = vec![];
    let Some(card) = &gpu.card else {
        return found;
    };
    let device = root.join("class/drm").join(card).join("device");
    let percent = |name: &str| number(&device.join(name)).map(|v| v.clamp(0, 100) as f64);
    if let Some(busy) = percent("gpu_busy_percent") {
        found.push(sensor(gpu, "busy", "core busy", Kind::Load, busy));
    }
    if let Some(busy) = percent("mem_busy_percent") {
        found.push(sensor(gpu, "mem_busy", "memory busy", Kind::Load, busy));
    }
    let used = number(&device.join("mem_info_vram_used"));
    let total = number(&device.join("mem_info_vram_total")).filter(|t| *t > 0);
    if let (Some(used), Some(total)) = (used, total) {
        let share = (used as f64 / total as f64 * 100.0).clamp(0.0, 100.0);
        found.push(sensor(gpu, "vram", "VRAM used", Kind::Load, share));
    }
    for (file, id, label) in [
        ("pp_dpm_sclk", "sclk", "core clock"),
        ("pp_dpm_mclk", "mclk", "memory clock"),
    ] {
        if let Some(mhz) = current_clock(&device.join(file)) {
            found.push(sensor(gpu, id, label, Kind::Frequency, mhz));
        }
    }
    let card_dir: PathBuf = root.join("class/drm").join(card);
    for (file, id, label) in [
        ("gt_cur_freq_mhz", "gt_cur", "core clock"),
        ("gt_act_freq_mhz", "gt_act", "core clock (actual)"),
    ] {
        if let Some(mhz) = number(&card_dir.join(file)) {
            found.push(sensor(gpu, id, label, Kind::Frequency, mhz.max(0) as f64));
        }
    }
    found
}

/// The clock in use in a list like `1: 1800Mhz *`: the line that has the star.
fn current_clock(path: &Path) -> Option<f64> {
    let text = fs::read_to_string(path).ok()?;
    text.lines()
        .take(16)
        .find(|line| line.trim_end().ends_with('*'))?
        .split_whitespace()
        .find_map(|word| word.to_ascii_lowercase().strip_suffix("mhz")?.parse().ok())
}

#[cfg(test)]
mod tests;
