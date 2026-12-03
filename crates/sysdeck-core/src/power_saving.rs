//! Savings a laptop can switch on: small settings of the hardware that cost a little speed or
//! a little wake-up time and save power. They are separate from the power profiles because each
//! is a switch of its own, and what it touches is decided here and nowhere else.
//!
//! The service writes exactly the files `files` lists, and the udev rule that lets it is made
//! for the same places in the NixOS module. Reading needs no privilege. What the kernel says is
//! untrusted: a file is read up to a few bytes and a value that is not what is expected counts
//! as "not set".

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

/// How much of a file is read: they hold a word.
const MAX_FILE: u64 = 64;
/// Most devices looked at for one saving.
const MAX_DEVICES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saving {
    /// USB devices sleep when idle (`power/control` is `auto`). Keyboards and mice are left
    /// alone, because waking them up costs a key press or a click.
    UsbAutosuspend,
    /// The link of SATA disks goes to a low power state when idle.
    SataLinkPower,
}

impl Saving {
    pub const ALL: [Saving; 2] = [Saving::UsbAutosuspend, Saving::SataLinkPower];

    /// The name the caller gives the service: nothing else is accepted.
    pub fn key(self) -> &'static str {
        match self {
            Self::UsbAutosuspend => "usb-autosuspend",
            Self::SataLinkPower => "sata-link-power",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// What a file holds with the saving on, and with it off.
    pub fn value(self, on: bool) -> &'static str {
        match (self, on) {
            (Self::UsbAutosuspend, true) => "auto",
            (Self::UsbAutosuspend, false) => "on",
            (Self::SataLinkPower, true) => "med_power_with_dipm",
            (Self::SataLinkPower, false) => "max_performance",
        }
    }
}

/// Whether a saving is on, on a machine where it can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Every file says the saving is on.
    On,
    /// Every file says it is off.
    Off,
    /// Some say one and some the other, or a value that is neither.
    Mixed,
}

fn word(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_FILE)
        .read_to_string(&mut text)
        .ok()?;
    let word = text.trim();
    let plain = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    plain.then(|| word.to_owned())
}

/// Whether a USB device has an interface of the human interface class (keyboards, mice).
fn is_input_device(device: &Path) -> bool {
    std::fs::read_dir(device)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let name = entry.file_name();
            name.to_string_lossy().contains(':')
                && word(&entry.path().join("bInterfaceClass")).as_deref() == Some("03")
        })
}

fn usb_files(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root.join("bus/usb/devices")) else {
        return vec![];
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().contains(':'))
        .filter(|e| !is_input_device(&e.path()))
        .map(|e| e.path().join("power/control"))
        .filter(|p| p.exists())
        .collect();
    files.sort();
    files.truncate(MAX_DEVICES);
    files
}

fn sata_files(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root.join("class/scsi_host")) else {
        return vec![];
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path().join("link_power_management_policy"))
        .filter(|p| p.exists())
        .collect();
    files.sort();
    files.truncate(MAX_DEVICES);
    files
}

/// Every file the saving may write: the ones that exist on this machine.
pub fn files(root: &Path, saving: Saving) -> Vec<PathBuf> {
    match saving {
        Saving::UsbAutosuspend => usb_files(root),
        Saving::SataLinkPower => sata_files(root),
    }
}

/// The state of a saving, or `None` when this machine has nothing for it.
pub fn state(root: &Path, saving: Saving) -> Option<State> {
    let files = files(root, saving);
    if files.is_empty() {
        return None;
    }
    let says = |on: bool| {
        files
            .iter()
            .all(|f| word(f).as_deref() == Some(saving.value(on)))
    };
    Some(if says(true) {
        State::On
    } else if says(false) {
        State::Off
    } else {
        State::Mixed
    })
}

#[cfg(test)]
mod tests;
