//! Safety barriers, URL/ID checks, and anti-TOCTOU identity pins before flashing firmware or
//! refreshing LVFS metadata over `org.freedesktop.fwupd`.

use crate::model::{BATTERY_INVALID, DaemonInfo, FirmwareDevice, Release};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Denial {
    InvalidId,
    InvalidHttpsUrl,
    InvalidLocalPath,
    Locked,
    NotUpdatable,
    NoUpgrade,
    NeedsAcPower,
    LowBattery { level: u32, min: u32 },
    NotPendingActivation,
    NotLocked,
}

/// Pinned state of a target firmware device, re-checked against a fresh `GetDevices()` + power
/// reading right before `Install`, `Activate`, `Unlock`, or `VerifyUpdate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevicePin {
    pub device_id: String,
    pub current_version: String,
}

impl DevicePin {
    pub fn of(dev: &FirmwareDevice) -> Result<Self, Denial> {
        if !valid_fwupd_id(&dev.device_id) {
            return Err(Denial::InvalidId);
        }
        Ok(Self {
            device_id: dev.device_id.clone(),
            current_version: dev.version.clone(),
        })
    }

    pub fn matches(&self, live: &FirmwareDevice) -> bool {
        self.device_id == live.device_id && self.current_version == live.version
    }
}

pub fn valid_fwupd_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Requires a strict `https://` URL with a non-empty host and no control characters or whitespace.
pub fn valid_https_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    !host.is_empty()
        && host.contains('.')
        && url.len() <= 512
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

pub fn valid_cab_path(path: &str) -> bool {
    path.starts_with('/')
        && path.len() <= 512
        && !path.chars().any(char::is_control)
        && std::path::Path::new(path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cab"))
}

pub fn check_power_for_flash(daemon: &DaemonInfo, dev: &FirmwareDevice) -> Result<(), Denial> {
    if dev.requires_ac() && daemon.on_battery {
        return Err(Denial::NeedsAcPower);
    }
    if daemon.battery_level != BATTERY_INVALID
        && daemon.battery_level <= 100
        && daemon.battery_threshold > 0
        && daemon.battery_level < daemon.battery_threshold
    {
        return Err(Denial::LowBattery {
            level: daemon.battery_level,
            min: daemon.battery_threshold,
        });
    }
    Ok(())
}

pub fn check_upgrade<'a>(
    daemon: &DaemonInfo,
    dev: &'a FirmwareDevice,
) -> Result<(DevicePin, &'a Release), Denial> {
    let pin = DevicePin::of(dev)?;
    if dev.is_locked() {
        return Err(Denial::Locked);
    }
    if !dev.is_updatable() {
        return Err(Denial::NotUpdatable);
    }
    check_power_for_flash(daemon, dev)?;
    let rel = dev.latest_upgrade().ok_or(Denial::NoUpgrade)?;
    if !valid_https_url(&rel.download_uri) {
        return Err(Denial::InvalidHttpsUrl);
    }
    Ok((pin, rel))
}

pub fn check_local_install(
    daemon: &DaemonInfo,
    dev: &FirmwareDevice,
    cab_path: &str,
) -> Result<DevicePin, Denial> {
    let pin = DevicePin::of(dev)?;
    if dev.is_locked() {
        return Err(Denial::Locked);
    }
    if !dev.is_updatable() {
        return Err(Denial::NotUpdatable);
    }
    if !valid_cab_path(cab_path) {
        return Err(Denial::InvalidLocalPath);
    }
    check_power_for_flash(daemon, dev)?;
    Ok(pin)
}

pub fn check_activate(dev: &FirmwareDevice) -> Result<DevicePin, Denial> {
    let pin = DevicePin::of(dev)?;
    if !dev.needs_activation() {
        return Err(Denial::NotPendingActivation);
    }
    Ok(pin)
}

pub fn check_unlock(dev: &FirmwareDevice) -> Result<DevicePin, Denial> {
    let pin = DevicePin::of(dev)?;
    if !dev.is_locked() {
        return Err(Denial::NotLocked);
    }
    Ok(pin)
}

#[cfg(test)]
mod tests;
