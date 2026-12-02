//! Where the settings of a profile live in `/sys`, and how to read them.
//!
//! The paths are listed here once: the service writes exactly these, and the udev rule that
//! lets it is generated from the same list in the NixOS module. Reading needs no privilege.
//! What the kernel says is untrusted: files are read up to a small size and a value that is
//! not one word of plain characters is left out.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use super::{Available, Current, Machine, Setting, Supply};

/// How much of a file is read: they hold a word, or a short list of them.
const MAX_FILE: u64 = 512;
/// Most processors looked at.
const MAX_CPUS: usize = 1024;
/// Longest word taken.
const MAX_WORD: usize = 32;

/// Where a setting is written, and for `Boost` which way the file reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    /// For `Boost` only: the file says `no_turbo`, so `on` is `0`.
    pub inverted: bool,
}

fn text(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()?;
    Some(text.trim().to_owned()).filter(|t| !t.is_empty())
}

/// A word of the kernel: short, and only letters, digits, `_` and `-`.
fn is_word(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= MAX_WORD
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn words(path: &Path) -> Vec<String> {
    text(path)
        .map(|t| {
            t.split_whitespace()
                .filter(|w| is_word(w))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn word(path: &Path) -> Option<String> {
    text(path).filter(|w| is_word(w))
}

/// The folders `cpu0`, `cpu1`... of the processors, in order.
pub fn cpus(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root.join("devices/system/cpu")) else {
        return vec![];
    };
    let mut found: Vec<(u32, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let n = e
                .file_name()
                .into_string()
                .ok()?
                .strip_prefix("cpu")?
                .parse()
                .ok()?;
            Some((n, e.path()))
        })
        .collect();
    found.sort();
    found.into_iter().take(MAX_CPUS).map(|(_, p)| p).collect()
}

/// The place of the platform profile: the class that new kernels have, or the old file.
fn platform_files(root: &Path) -> Option<(PathBuf, PathBuf)> {
    let class = root.join("class/platform-profile/platform-profile-0");
    if class.join("profile").exists() {
        return Some((class.join("profile"), class.join("choices")));
    }
    let acpi = root.join("firmware/acpi");
    acpi.join("platform_profile").exists().then(|| {
        (
            acpi.join("platform_profile"),
            acpi.join("platform_profile_choices"),
        )
    })
}

/// Where boost is: the file of the cpufreq drivers, or `no_turbo` of intel_pstate.
fn boost_file(root: &Path) -> Option<Target> {
    let cpu = root.join("devices/system/cpu");
    let plain = cpu.join("cpufreq/boost");
    if plain.exists() {
        return Some(Target {
            path: plain,
            inverted: false,
        });
    }
    let intel = cpu.join("intel_pstate/no_turbo");
    intel.exists().then_some(Target {
        path: intel,
        inverted: true,
    })
}

/// Every file a profile may write for `setting`: the ones that exist on this machine.
pub fn targets(root: &Path, setting: Setting) -> Vec<Target> {
    let file = |path: PathBuf| Target {
        path,
        inverted: false,
    };
    match setting {
        Setting::Governor => cpus(root)
            .into_iter()
            .map(|c| c.join("cpufreq/scaling_governor"))
            .filter(|p| p.exists())
            .map(file)
            .collect(),
        Setting::Preference => cpus(root)
            .into_iter()
            .map(|c| c.join("cpufreq/energy_performance_preference"))
            .filter(|p| p.exists())
            .map(file)
            .collect(),
        Setting::Boost => boost_file(root).into_iter().collect(),
        Setting::Platform => platform_files(root)
            .map(|(profile, _)| file(profile))
            .into_iter()
            .collect(),
    }
}

/// What the kernel offers, read from the first processor (they are alike).
pub fn available(root: &Path) -> Available {
    let first = cpus(root).into_iter().next().map(|c| c.join("cpufreq"));
    let list = |name: &str| {
        first
            .as_ref()
            .map(|d| words(&d.join(name)))
            .unwrap_or_default()
    };
    Available {
        governors: list("scaling_available_governors"),
        preferences: list("energy_performance_available_preferences"),
        platform: platform_files(root)
            .map(|(_, choices)| words(&choices))
            .unwrap_or_default(),
        boost: boost_file(root).is_some(),
    }
}

/// What is set now.
pub fn current(root: &Path) -> Current {
    let first = cpus(root).into_iter().next().map(|c| c.join("cpufreq"));
    let read = |name: &str| first.as_ref().and_then(|d| word(&d.join(name)));
    Current {
        governor: read("scaling_governor"),
        preference: read("energy_performance_preference"),
        boost: boost_file(root).and_then(|t| {
            let on = word(&t.path)? == "1";
            Some(on != t.inverted)
        }),
        platform: platform_files(root).and_then(|(profile, _)| word(&profile)),
    }
}

/// Laptop or desktop, and whether the power comes from a battery: a laptop has a battery or
/// a chassis of a portable kind, and is on battery when it has one that discharges and no
/// mains supply that is online.
pub fn supply(root: &Path) -> Supply {
    let supplies = root.join("class/power_supply");
    let mut battery = false;
    let (mut discharging, mut mains) = (false, false);
    for entry in std::fs::read_dir(&supplies)
        .into_iter()
        .flatten()
        .flatten()
        .take(32)
    {
        match word(&entry.path().join("type")).as_deref() {
            Some("Battery") => {
                battery = true;
                discharging |= word(&entry.path().join("status")).as_deref() == Some("Discharging");
            }
            Some("Mains" | "USB") => {
                mains |= word(&entry.path().join("online")).as_deref() == Some("1")
            }
            _ => {}
        }
    }
    // The chassis types of laptops, notebooks, tablets and the like (SMBIOS).
    let portable = word(&root.join("class/dmi/id/chassis_type"))
        .and_then(|t| t.parse::<u32>().ok())
        .is_some_and(|t| matches!(t, 8..=11 | 14 | 30..=32));
    Supply {
        machine: if battery || portable {
            Machine::Laptop
        } else {
            Machine::Desktop
        },
        on_battery: battery && discharging && !mains,
    }
}

#[cfg(test)]
mod tests;
