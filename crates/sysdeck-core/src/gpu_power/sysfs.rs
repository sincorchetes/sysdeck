//! Where the power limit of a card is in `/sys`, and how to read it.
//!
//! A card is a `hwmon` chip whose `device` link names a PCI device of the display class, and that
//! has `power1_cap` with the least and the most it takes (`power1_cap_min` and `power1_cap_max`).
//! The least and the most are read each time, from the chip: they are what a limit is checked
//! against, never numbers of ours. Reading is free; what the service may write is only that one
//! file of that one card.

use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use super::{Card, is_card_id};

const MAX_CHIPS: usize = 64;
const MAX_FILE: u64 = 32;

fn number(path: &Path) -> Option<u64> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()?;
    text.trim().parse().ok()
}

/// Microwatts in a file, as whole watts.
fn watts(path: &Path) -> Option<u32> {
    u32::try_from(number(path)?.saturating_add(500_000) / 1_000_000).ok()
}

/// The PCI address a `device` link names, if the device is a display controller (class `0x03`).
fn display_device(root: &Path, chip: &Path) -> Option<String> {
    let pci = fs::read_link(chip.join("device"))
        .ok()?
        .file_name()?
        .to_str()?
        .to_owned();
    let class = fs::read_to_string(root.join("bus/pci/devices").join(&pci).join("class")).ok()?;
    let class = u32::from_str_radix(class.trim().strip_prefix("0x")?, 16).ok()?;
    (class >> 16 == 0x03 && is_card_id(&pci)).then_some(pci)
}

/// Whether the driver has put the card at `id` to sleep. Its `runtime_status` is the one file
/// that can be read without waking it.
fn is_asleep(root: &Path, id: &str) -> bool {
    let status = root
        .join("bus/pci/devices")
        .join(id)
        .join("power/runtime_status");
    let mut text = String::new();
    let read = File::open(status).and_then(|file| file.take(MAX_FILE).read_to_string(&mut text));
    read.is_ok() && matches!(text.trim(), "suspended" | "suspending")
}

/// What a card's chip says, and where its limit is written. A card in `asleep` (by its PCI
/// address), or one that its driver says is asleep, is not read: reading its files would wake
/// it, and anyone can ask the service to (finding A-18 of the audit of 2026-12-29).
fn read(root: &Path, chip: &Path, asleep: &[String]) -> Option<(Card, PathBuf)> {
    let id = display_device(root, chip)?;
    if asleep.contains(&id) || is_asleep(root, &id) {
        return None;
    }
    let cap = chip.join("power1_cap");
    let (min, max) = (
        watts(&chip.join("power1_cap_min"))?,
        watts(&chip.join("power1_cap_max"))?,
    );
    if !cap.exists() || min == 0 || min > max {
        return None;
    }
    let card = Card {
        id,
        hwmon: chip.file_name()?.to_string_lossy().into_owned(),
        current: watts(&cap),
        min,
        max,
        default: watts(&chip.join("power1_cap_default")),
    };
    Some((card, cap))
}

fn found(root: &Path, asleep: &[String]) -> Vec<(Card, PathBuf)> {
    let Ok(entries) = fs::read_dir(root.join("class/hwmon")) else {
        return vec![];
    };
    let mut chips: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    chips.sort();
    chips
        .into_iter()
        .take(MAX_CHIPS)
        .filter_map(|chip| read(root, &chip, asleep))
        .collect()
}

/// The cards whose limit software may change, with what they say now, except those in
/// `asleep` (PCI addresses of cards the driver has put to sleep).
pub fn cards(root: &Path, asleep: &[String]) -> Vec<Card> {
    found(root, asleep)
        .into_iter()
        .map(|(card, _)| card)
        .collect()
}

/// The card at `id` and the file its limit is written to, if the machine has such a card.
pub fn card(root: &Path, id: &str) -> Option<(Card, PathBuf)> {
    if !is_card_id(id) {
        return None;
    }
    found(root, &[]).into_iter().find(|(card, _)| card.id == id)
}

#[cfg(test)]
mod tests;
