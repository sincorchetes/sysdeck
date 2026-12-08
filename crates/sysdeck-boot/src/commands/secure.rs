//! Secure Boot, with `sbctl` (own keys) and `mokutil` (shim's list of the owner's keys).

use super::{Change, Refusal, Written, plain, warned};
use crate::read::{Firmware, SecureBoot};

/// A full path made of characters that mean nothing to a shell.
fn path(text: &str) -> Result<&str, Refusal> {
    let plain = text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./+@".contains(c));
    let full = text.starts_with('/') && !text.split('/').any(|step| step == "..");
    (plain && full).then_some(text).ok_or(Refusal::Path)
}

pub fn command(change: &Change, firmware: &Firmware) -> Written {
    if let Change::OwnerKey(file) = change {
        if !firmware.mokutil {
            return Err(Refusal::NoMokutil);
        }
        let file = path(file)?;
        return warned(format!("sudo mokutil --import {file}"), "warn.owner_key");
    }
    if !firmware.sbctl {
        return Err(Refusal::NoSbctl);
    }
    match change {
        Change::SecureStatus => plain("sudo sbctl status"),
        Change::SecureVerify => plain("sudo sbctl verify"),
        Change::CreateKeys => plain("sudo sbctl create-keys"),
        // The firmware only takes new keys in setup mode. Microsoft's stay: some cards and
        // other systems do not start without them.
        Change::EnrollKeys if firmware.secure_boot == SecureBoot::SetupMode => {
            warned("sudo sbctl enroll-keys --microsoft", "warn.enroll")
        }
        Change::EnrollKeys => Err(Refusal::NotSetupMode),
        Change::Sign(file) => plain(format!("sudo sbctl sign -s {}", path(file)?)),
        _ => Err(Refusal::NoWay),
    }
}
