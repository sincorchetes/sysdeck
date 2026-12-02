//! How a saved wired profile behaves, apart from how it logs in or addresses: whether it
//! connects by itself and in which order, whether the connection is metered, the hardware
//! address shown to the network, the size of its packets (MTU), the speed and duplex of
//! the link and whether the machine wakes up for packets from the network (Wake-on-LAN).
//!
//! NetworkManager asks polkit itself (`settings.modify.system`) when saving, so no service
//! of ours is involved. The secrets of the profile are read back and sent again with it.

use zbus::Connection;

pub use crate::behavior::{MacMode, Metered, PRIORITY, is_mac};
use crate::{
    behavior::ProfileError,
    netconf::client::{bus, proxy, settings_of, with_secrets},
};

/// Smallest and largest MTU taken; 0 leaves it to the network (DHCP) or the driver.
pub const MTU: std::ops::RangeInclusive<u32> = 68..=65_535;
/// The speeds, in Mbit/s, that can be forced.
pub const SPEEDS: [u32; 6] = [10, 100, 1000, 2500, 5000, 10_000];

/// How the speed and duplex of the link are settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Negotiation {
    /// What the driver does.
    Default,
    /// Both ends agree on the best they share.
    Auto,
    /// The link is forced to this speed and duplex.
    Fixed { speed: u32, full_duplex: bool },
}

/// Whether the machine wakes up for packets from the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeOnLan {
    /// What the driver or the NetworkManager configuration says.
    Default,
    /// NetworkManager does not touch it.
    Ignore,
    Off,
    /// Only for the "magic packet" made for it.
    Magic,
    /// For any of the kinds of packet there are.
    Any,
    /// A combination set by hand, kept as it is.
    Custom(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WiredSettings {
    pub autoconnect: bool,
    pub priority: i32,
    pub metered: Metered,
    pub mac: MacMode,
    /// Bytes per packet; 0 leaves it as it is.
    pub mtu: u32,
    pub negotiation: Negotiation,
    pub wake_on_lan: WakeOnLan,
}

/// Why settings cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Priority,
    Mac,
    Mtu,
    Speed,
}

pub type SettingsError = ProfileError<Invalid>;

/// Checks the settings before anything is sent.
pub fn validate(settings: &WiredSettings) -> Result<(), Invalid> {
    if !PRIORITY.contains(&settings.priority) {
        return Err(Invalid::Priority);
    }
    if settings.mtu != 0 && !MTU.contains(&settings.mtu) {
        return Err(Invalid::Mtu);
    }
    if let Negotiation::Fixed { speed, .. } = settings.negotiation
        && !SPEEDS.contains(&speed)
    {
        return Err(Invalid::Speed);
    }
    match &settings.mac {
        MacMode::Fixed(mac) if !is_mac(mac) => Err(Invalid::Mac),
        _ => Ok(()),
    }
}

mod wire;

use wire::{read_settings, write_settings};

/// What the profile holds now.
pub async fn read(connection: &Connection, profile: &str) -> Result<WiredSettings, SettingsError> {
    let proxy = proxy(connection, profile).await?;
    read_settings(&settings_of(&proxy).await?).ok_or(SettingsError::WrongKind)
}

/// Saves `settings` in the profile, leaving the rest of it (and its secrets) as it is.
pub async fn save(
    connection: &Connection,
    profile: &str,
    settings: &WiredSettings,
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
