//! Safety checks and anti-TOCTOU identity pins for USBGuard (`org.usbguard1`) and Thunderbolt
//! (`org.freedesktop.bolt`) operations.

use crate::model::{BoltDevice, BoltStatus, GuardTarget, UsbClass, UsbDevice, rule::GuardEntry};

pub const BOLT_DEVICE_PREFIX: &str = "/org/freedesktop/bolt/devices/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denial {
    NoUsbGuard,
    RootHub,
    BoltHost,
    InvalidBoltId,
    Disconnected,
    AlreadyAuthorized,
    AlreadyStored,
    NotStored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmKind {
    /// Simple `y` confirmation (allowing a device, blocking a non-HID peripheral, Thunderbolt).
    YesNo,
    /// Typing `vendor:product` (or port when no ID exists) before rejecting any USB device or
    /// blocking an HID keyboard/mouse or storage device.
    TypeId,
}

/// Identity pin of a USBGuard device, re-checked against a fresh `listDevices("match")` call right
/// before `applyDevicePolicy` so sequential ID shifts never hit a different peripheral.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbGuardPin {
    pub guard_id: u32,
    pub vendor_id: String,
    pub product_id: String,
    pub hash: String,
}

impl UsbGuardPin {
    pub fn of(dev: &UsbDevice) -> Option<Self> {
        Some(Self {
            guard_id: dev.guard_id?,
            vendor_id: dev.vendor_id.clone(),
            product_id: dev.product_id.clone(),
            hash: dev.guard_hash.clone(),
        })
    }

    pub fn matches_entry(&self, live: &GuardEntry) -> bool {
        self.guard_id == live.id
            && self.vendor_id == live.vendor_id
            && self.product_id == live.product_id
            && (self.hash.is_empty() || live.hash.is_empty() || self.hash == live.hash)
    }
}

/// Identity pin of a Thunderbolt peripheral, re-checked against live `org.freedesktop.bolt1.Device`
/// properties right before `Authorize`, `EnrollDevice`, or `ForgetDevice`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoltPin {
    pub object_path: String,
    pub uid: String,
}

impl BoltPin {
    pub fn of(dev: &BoltDevice) -> Result<Self, Denial> {
        if dev.is_host {
            return Err(Denial::BoltHost);
        }
        if !valid_bolt_path(&dev.object_path) || !valid_bolt_uid(&dev.uid) {
            return Err(Denial::InvalidBoltId);
        }
        Ok(Self {
            object_path: dev.object_path.clone(),
            uid: dev.uid.clone(),
        })
    }
}

pub fn valid_bolt_path(path: &str) -> bool {
    path.starts_with(BOLT_DEVICE_PREFIX) && path.len() > BOLT_DEVICE_PREFIX.len()
}

pub fn valid_bolt_uid(uid: &str) -> bool {
    !uid.is_empty() && uid.len() <= 64 && uid.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

pub fn check_usb_policy(dev: &UsbDevice, target: GuardTarget) -> Result<ConfirmKind, Denial> {
    if dev.guard_id.is_none() {
        return Err(Denial::NoUsbGuard);
    }
    if dev.is_root_hub && target != GuardTarget::Allow {
        return Err(Denial::RootHub);
    }
    let risky = target == GuardTarget::Reject
        || (target == GuardTarget::Block
            && (dev.has_class(UsbClass::Hid) || dev.has_class(UsbClass::Storage)));
    Ok(if risky {
        ConfirmKind::TypeId
    } else {
        ConfirmKind::YesNo
    })
}

/// Token the user must type for [`ConfirmKind::TypeId`]: `xxxx:yyyy` when present, else port name.
pub fn confirm_token(dev: &UsbDevice) -> String {
    let id = dev.usb_id();
    if id.is_empty() { dev.port.clone() } else { id }
}

pub fn check_bolt_authorize(dev: &BoltDevice) -> Result<BoltPin, Denial> {
    let pin = BoltPin::of(dev)?;
    if dev.status == BoltStatus::Disconnected {
        return Err(Denial::Disconnected);
    }
    if dev.status.is_authorized() {
        return Err(Denial::AlreadyAuthorized);
    }
    Ok(pin)
}

pub fn check_bolt_enroll(dev: &BoltDevice) -> Result<BoltPin, Denial> {
    let pin = BoltPin::of(dev)?;
    if dev.stored {
        return Err(Denial::AlreadyStored);
    }
    if dev.status == BoltStatus::Disconnected {
        return Err(Denial::Disconnected);
    }
    Ok(pin)
}

pub fn check_bolt_forget(dev: &BoltDevice) -> Result<BoltPin, Denial> {
    let pin = BoltPin::of(dev)?;
    if !dev.stored {
        return Err(Denial::NotStored);
    }
    Ok(pin)
}

#[cfg(test)]
mod tests;
