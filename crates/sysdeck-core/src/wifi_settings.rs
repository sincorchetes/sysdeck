//! How a saved WiFi profile behaves, apart from how it logs in or addresses: whether it
//! connects by itself and in which order, whether the connection is metered, how the
//! hardware address is shown to the network, and which access point and band it may use.
//!
//! NetworkManager asks polkit itself (`settings.modify.system`) when saving, so no service
//! of ours is involved. The secrets of the profile are read back and sent again with it,
//! so editing a setting never loses a password.

use zbus::Connection;

pub use crate::behavior::{MacMode, Metered, PRIORITY, is_mac};
use crate::{
    behavior::ProfileError,
    netconf::client::{bus, proxy, settings_of, with_secrets},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    Any,
    /// 5 GHz.
    A,
    /// 2.4 GHz.
    Bg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSave {
    Default,
    Ignore,
    Disable,
    Enable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiSettings {
    pub autoconnect: bool,
    pub priority: i32,
    pub metered: Metered,
    pub mac: MacMode,
    /// The only access point it may use, as `AA:BB:CC:DD:EE:FF`; empty means any.
    pub bssid: String,
    pub band: Band,
    pub power_save: PowerSave,
}

/// Why settings cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Priority,
    Bssid,
    Mac,
}

pub type SettingsError = ProfileError<Invalid>;

/// Checks the settings before anything is sent.
pub fn validate(settings: &WifiSettings) -> Result<(), Invalid> {
    if !PRIORITY.contains(&settings.priority) {
        return Err(Invalid::Priority);
    }
    if !settings.bssid.is_empty() && !is_mac(&settings.bssid) {
        return Err(Invalid::Bssid);
    }
    match &settings.mac {
        MacMode::Fixed(mac) if !is_mac(mac) => Err(Invalid::Mac),
        _ => Ok(()),
    }
}

mod wire;

use wire::{read_settings, write_settings};

/// What the profile holds now.
pub async fn read(connection: &Connection, profile: &str) -> Result<WifiSettings, SettingsError> {
    let proxy = proxy(connection, profile).await?;
    read_settings(&settings_of(&proxy).await?).ok_or(SettingsError::WrongKind)
}

/// Saves `settings` in the profile, leaving the rest of it (and its secrets) as it is.
pub async fn save(
    connection: &Connection,
    profile: &str,
    settings: &WifiSettings,
) -> Result<(), SettingsError> {
    validate(settings).map_err(SettingsError::Invalid)?;
    let proxy = proxy(connection, profile).await?;
    let current = settings_of(&proxy).await?;
    let written = write_settings(current, settings).ok_or(SettingsError::WrongKind)?;
    let written = with_secrets(&proxy, written).await?;
    proxy
        .call::<_, _, ()>("Update", &(written,))
        .await
        .map_err(|e| SettingsError::from(bus(&e)))
}

#[cfg(test)]
mod tests;
