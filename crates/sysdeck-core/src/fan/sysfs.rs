//! Where the fans are in `/sys`, and where the controls of each one are.
//!
//! A fan is a `pwmN` that has a `pwmN_enable` beside it in a `hwmon` folder. Reading is free;
//! what the service may write is only those two files of a fan, found again by its id each
//! time, never by a path from outside.

use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use super::{Fan, is_fan_id, percent_of};

/// Most chips and fans looked at.
const MAX_CHIPS: usize = 64;
const MAX_FANS: usize = 128;
const MAX_FILE: u64 = 64;

/// The two files a fan is controlled with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Controls {
    pub pwm: PathBuf,
    pub enable: PathBuf,
}

fn number(path: &Path) -> Option<i64> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()?;
    text.trim().parse().ok()
}

fn word(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()?;
    Some(text.trim().to_owned()).filter(|w| !w.is_empty())
}

/// The name of a chip's place: what its `device` link names, or its own folder.
fn place(chip: &Path) -> String {
    fs::read_link(chip.join("device"))
        .ok()
        .and_then(|l| l.file_name().map(|n| n.to_string_lossy().into_owned()))
        .or_else(|| chip.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

/// Every fan the machine lets software control: `(id, chip, controls, folder of the chip)`.
fn found(root: &Path, asleep: &[String]) -> Vec<(String, String, Controls, PathBuf)> {
    let Ok(entries) = fs::read_dir(root.join("class/hwmon")) else {
        return vec![];
    };
    let mut chips: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    chips.sort();
    let mut fans = vec![];
    for chip in chips.into_iter().take(MAX_CHIPS) {
        if asleep.contains(&place(&chip)) {
            continue;
        }
        let name = word(&chip.join("name")).unwrap_or_default();
        for n in 1..=16 {
            let controls = Controls {
                pwm: chip.join(format!("pwm{n}")),
                enable: chip.join(format!("pwm{n}_enable")),
            };
            if !controls.pwm.exists() || !controls.enable.exists() {
                continue;
            }
            let id = format!("{name}:{}:{n}", place(&chip));
            if is_fan_id(&id) {
                fans.push((id, name.clone(), controls, chip.clone()));
            }
        }
    }
    fans.truncate(MAX_FANS);
    fans
}

/// The fans, with what they do now.
pub fn fans(root: &Path, asleep: &[String]) -> Vec<Fan> {
    found(root, asleep)
        .into_iter()
        .map(|(id, chip, controls, folder)| {
            let n = controls
                .pwm
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or("pwm0")
                .trim_start_matches("pwm")
                .to_owned();
            Fan {
                id,
                chip,
                hwmon: folder
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                index: n.parse().unwrap_or(0),
                rpm: number(&folder.join(format!("fan{n}_input")))
                    .and_then(|v| u32::try_from(v).ok()),
                enable: number(&controls.enable).and_then(|v| u32::try_from(v).ok()),
                percent: number(&controls.pwm)
                    .and_then(|v| u8::try_from(v).ok())
                    .map(percent_of),
            }
        })
        .collect()
}

/// The controls of the fan called `id`, if the machine has one by that name.
pub fn controls(root: &Path, id: &str) -> Option<Controls> {
    if !is_fan_id(id) {
        return None;
    }
    found(root, &[])
        .into_iter()
        .find(|(found, ..)| found == id)
        .map(|(_, _, c, _)| c)
}

/// The highest temperature any chip reports, in degrees: what the guard looks at.
pub fn hottest(root: &Path) -> Option<f64> {
    let mut highest: Option<f64> = None;
    for chip in fs::read_dir(root.join("class/hwmon"))
        .into_iter()
        .flatten()
        .flatten()
        .take(MAX_CHIPS)
    {
        for n in 1..=16 {
            if let Some(milli) = number(&chip.path().join(format!("temp{n}_input"))) {
                let degrees = milli as f64 / 1000.0;
                // A sensor that reports nonsense (a disconnected probe) is not a reading.
                if (-40.0..=150.0).contains(&degrees) {
                    highest = Some(highest.map_or(degrees, |h| h.max(degrees)));
                }
            }
        }
    }
    highest
}

#[cfg(test)]
mod tests;
