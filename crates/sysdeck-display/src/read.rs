//! The lights of the machine, read from `/sys/class/backlight` and `/sys/class/leds`, read-only and
//! unprivileged, with no process spawned: the kernel makes those files readable by anyone.
//!
//! The files are untrusted: each is read up to a few bytes and must hold a number, a name must be
//! plain characters, and at most 16 lights of each kind are looked at.

use std::{fs::File, io::Read, path::Path};

use crate::model::{Device, Subsystem, clean};

const MOST: usize = 16;
const MAX_FILE: u64 = 32;

fn text(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()
        .map(|_| text.trim().to_owned())
}

fn number(path: &Path) -> Option<u32> {
    text(path)?.parse().ok()
}

pub fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))
}

fn lights(
    root: &Path,
    folder: &str,
    subsystem: Subsystem,
    wanted: impl Fn(&str) -> bool,
) -> Vec<Device> {
    let Ok(entries) = std::fs::read_dir(root.join("sys/class").join(folder)) else {
        return vec![];
    };
    let mut found: Vec<Device> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if !plain(&name) || !wanted(&name) {
                return None;
            }
            let dir = entry.path();
            let max = number(&dir.join("max_brightness"))?;
            // A screen says what it is really at in `actual_brightness`; a light only has one file.
            let value = number(&dir.join("actual_brightness"))
                .or_else(|| number(&dir.join("brightness")))?;
            Some(Device {
                subsystem,
                kind: text(&dir.join("type"))
                    .map(|t| clean(&t))
                    .unwrap_or_default(),
                name,
                value: value.min(max),
                max,
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.truncate(MOST);
    found
}

/// Every screen and keyboard light under `root` (`/` on a machine): the screens first.
pub fn read(root: &Path) -> Vec<Device> {
    let mut devices = lights(root, "backlight", Subsystem::Backlight, |_| true);
    // The other lights of `leds` (caps lock, the microphone) are not brightness anyone sets.
    devices.extend(lights(root, "leds", Subsystem::Leds, |n| {
        n.ends_with("kbd_backlight")
    }));
    devices
}

#[cfg(test)]
mod tests;
