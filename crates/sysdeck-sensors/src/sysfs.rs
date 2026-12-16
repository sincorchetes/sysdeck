//! Reading the sensors from `/sys`.
//!
//! This is the **documented exception** to the rule that everything goes through D-Bus and
//! systemd: the kernel gives these through files. It is read-only, runs unprivileged as the
//! user of the TUI, spawns no process and has no `unsafe` of ours. What a driver says is
//! untrusted: names are cleaned and bounded, a file that is not a number is a sensor that is
//! left out, and the number of sensors is bounded.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use std::sync::{Arc, OnceLock};

use crate::{
    gpu,
    model::{Kind, MAX_SENSORS, Sensor, Snapshot, clean},
    nvidia::{self, Nvidia},
};

/// The longest chip name or label taken.
const MAX_NAME: usize = 40;
/// How much of a file is read: they hold one number.
const MAX_FILE: u64 = 64;
/// Most processors and graphics cards looked at.
const MAX_DEVICES: usize = 256;

/// Where the readings come from, so that tests read a tree of their own.
pub trait Source: Send + Sync + 'static {
    fn read(&self) -> Snapshot;
}

/// The `/sys` of this machine, or a tree laid out like it.
pub struct Sysfs {
    root: PathBuf,
    /// NVIDIA's proprietary driver, when it is loaded: it has nothing in `/sys` to read.
    nvidia: OnceLock<Option<Arc<dyn Nvidia>>>,
}

impl Default for Sysfs {
    fn default() -> Self {
        Self {
            root: "/sys".into(),
            nvidia: OnceLock::new(),
        }
    }
}

impl Sysfs {
    #[cfg(test)]
    /// A tree laid out like `/sys`, with no NVIDIA driver.
    pub fn at(root: PathBuf) -> Self {
        Self {
            root,
            nvidia: OnceLock::from(None),
        }
    }

    /// The same, with a reader of NVIDIA cards.
    #[cfg(test)]
    pub fn with_nvidia(root: PathBuf, nvidia: Arc<dyn Nvidia>) -> Self {
        Self {
            root,
            nvidia: OnceLock::from(Some(nvidia)),
        }
    }
}

impl Source for Sysfs {
    fn read(&self) -> Snapshot {
        let (asleep, gpus): (Vec<_>, Vec<_>) = gpu::detect(&self.root)
            .into_iter()
            .partition(|g| gpu::is_asleep(&self.root, g));
        let sleeping_at: Vec<String> = asleep.iter().map(|g| g.pci.clone()).collect();
        let owners = gpu::hwmon_owners(&self.root, &gpus);
        let resting = gpu::hwmon_owners(&self.root, &asleep);
        let mut sensors = hwmon(&self.root.join("class/hwmon"), &owners, &resting);
        sensors.extend(frequencies(&self.root.join("devices/system/cpu")));
        sensors.extend(gpus.iter().flat_map(|g| gpu::sensors(&self.root, g)));
        // NVML is opened the first time, on the job's own thread, and only if the driver is loaded.
        if let Some(cards) = self.nvidia.get_or_init(|| nvidia::open(&self.root)) {
            sensors.extend(nvidia::sensors(&cards.read(&sleeping_at)));
        }
        sensors.truncate(MAX_SENSORS);
        let fans = sysdeck_core::fan::sysfs::fans(&self.root, &sleeping_at);
        let cards = sysdeck_core::gpu_power::sysfs::cards(&self.root, &sleeping_at);
        Snapshot {
            sensors,
            fans,
            cards,
            sleeping: asleep.iter().map(gpu::Gpu::label).collect(),
            scheduler: scheduler(&self.root.join("kernel/sched_ext")),
        }
    }
}

/// A number in a file, if it holds one.
pub(crate) fn number(path: &Path) -> Option<i64> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()?;
    text.trim().parse().ok()
}

pub(crate) fn word(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()?;
    Some(clean(text.trim(), MAX_NAME)).filter(|t| !t.is_empty())
}

/// The folders of a directory whose names start with `prefix` and end in digits, in order.
fn numbered(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut found: Vec<(u32, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let n: u32 = name.strip_prefix(prefix)?.parse().ok()?;
            Some((n, e.path()))
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .take(MAX_DEVICES)
        .map(|(_, p)| p)
        .collect()
}

/// What each kind of file is, and how its number becomes what a person reads.
const KINDS: [(&str, Kind, f64); 6] = [
    ("temp", Kind::Temperature, 1000.0),
    ("fan", Kind::Fan, 1.0),
    ("in", Kind::Voltage, 1000.0),
    ("curr", Kind::Current, 1000.0),
    ("power", Kind::Power, 1_000_000.0),
    ("freq", Kind::Frequency, 1_000_000.0),
];

/// The readings of every chip but those of `resting` cards, which would wake up.
fn hwmon(
    dir: &Path,
    owners: &HashMap<String, String>,
    resting: &HashMap<String, String>,
) -> Vec<Sensor> {
    let mut sensors = vec![];
    for chip_dir in numbered(dir, "hwmon") {
        let id = chip_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if resting.contains_key(&id) {
            continue;
        }
        let chip = owners
            .get(&id)
            .cloned()
            .or_else(|| word(&chip_dir.join("name")))
            .unwrap_or_else(|| id.clone());
        let names: HashSet<String> = fs::read_dir(&chip_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        for (prefix, kind, divisor) in KINDS {
            for n in indices(&names, prefix) {
                let file = |suffix: &str| chip_dir.join(format!("{prefix}{n}_{suffix}"));
                let Some(value) = number(&file("input")).or_else(|| number(&file("average")))
                else {
                    continue;
                };
                let limit = |suffix: &str| {
                    (kind == Kind::Temperature)
                        .then(|| number(&file(suffix)))
                        .flatten()
                        .map(|v| v as f64 / divisor)
                };
                sensors.push(Sensor {
                    id: format!("{id}/{prefix}{n}"),
                    chip: chip.clone(),
                    label: word(&file("label")).unwrap_or_else(|| format!("{prefix}{n}")),
                    kind,
                    value: value as f64 / divisor,
                    high: limit("max"),
                    critical: limit("crit"),
                });
            }
        }
    }
    sensors
}

/// The numbers `n` for which the chip has a `{prefix}{n}_input` or `_average`, in order.
fn indices(names: &HashSet<String>, prefix: &str) -> Vec<u32> {
    let mut found: Vec<u32> = names
        .iter()
        .filter_map(|name| {
            let rest = name.strip_prefix(prefix)?;
            let (n, suffix) = rest.split_once('_')?;
            matches!(suffix, "input" | "average")
                .then(|| n.parse().ok())
                .flatten()
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// The frequency each processor runs at now, in MHz.
fn frequencies(cpu: &Path) -> Vec<Sensor> {
    numbered(cpu, "cpu")
        .into_iter()
        .filter_map(|dir| {
            let kilohertz = number(&dir.join("cpufreq/scaling_cur_freq"))?;
            let name = dir.file_name()?.to_string_lossy().into_owned();
            Some(Sensor {
                id: format!("cpu/{name}"),
                chip: "cpufreq".into(),
                label: name,
                kind: Kind::Frequency,
                value: kilohertz as f64 / 1000.0,
                high: None,
                critical: None,
            })
        })
        .collect()
}

/// The scheduler of the CPU, when sched_ext has one in charge.
fn scheduler(dir: &Path) -> Option<String> {
    (word(&dir.join("state"))? == "enabled")
        .then(|| word(&dir.join("root/ops")))
        .flatten()
}

#[cfg(test)]
mod sleep_tests;
#[cfg(test)]
mod tests;
