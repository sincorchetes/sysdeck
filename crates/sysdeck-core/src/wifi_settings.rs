//! How a saved WiFi profile behaves, apart from how it logs in or addresses: whether it
//! connects by itself and in which order, whether the connection is metered, how the
//! hardware address is shown to the network, and which access point and band it may use.
//!
//! NetworkManager asks polkit itself (`settings.modify.system`) when saving, so no service
//! of ours is involved. The secrets of the profile are read back and sent again with it,
//! so editing a setting never loses a password.

use zbus::Connection;

use crate::netconf::{
    ClientError,
    client::{bus, proxy, settings_of, with_secrets},
};

/// Lowest and highest priority of automatic connection NetworkManager accepts.
pub const PRIORITY: std::ops::RangeInclusive<i32> = -999..=999;

/// Whether the connection is paid by the amount of data, as NetworkManager understands it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metered {
    /// NetworkManager decides (a phone's hotspot is guessed to be metered).
    Unknown,
    Yes,
    No,
}

/// Which hardware address is shown to the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacMode {
    /// What the NetworkManager configuration says.
    Default,
    /// The one of the hardware.
    Permanent,
    /// The one the interface has now.
    Preserve,
    /// A new random one at each connection.
    Random,
    /// One that is random but always the same for this network.
    Stable,
    /// An address someone set by hand, kept as it is.
    Fixed(String),
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    /// The profile is not a WiFi one.
    NotWifi,
    Invalid(Invalid),
    /// NetworkManager's own reason, or the name of its error.
    Bus(String),
}

impl From<ClientError> for SettingsError {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::Bus(reason) => Self::Bus(reason),
            ClientError::Edit(_) => Self::NotWifi,
        }
    }
}

/// A hardware address: six pairs of hexadecimal digits separated by colons.
pub fn is_mac(text: &str) -> bool {
    let parts: Vec<&str> = text.split(':').collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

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
    read_settings(&settings_of(&proxy).await?).ok_or(SettingsError::NotWifi)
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
    let written = write_settings(current, settings).ok_or(SettingsError::NotWifi)?;
    let written = with_secrets(&proxy, written).await?;
    proxy
        .call::<_, _, ()>("Update", &(written,))
        .await
        .map_err(|e| SettingsError::from(bus(&e)))
}

#[cfg(test)]
mod tests;
