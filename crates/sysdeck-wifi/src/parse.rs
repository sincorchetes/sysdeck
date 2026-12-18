//! Turns the properties NetworkManager answers with into the panel's own model.
//!
//! Everything in the answer is untrusted: access points choose their own names, and a
//! crowded place sends more of them than the panel can show. So names are cleaned, the
//! number of things is bounded, and a property of the wrong type is left out, never a
//! panic.

use std::collections::HashMap;

use zbus::{Array, ObjectPath, OwnedVariant, Variant};

use crate::model::{
    Connectivity, HOTSPOT_ID, Interface, LinkState, MAX_NETWORKS, Network, Security, Snapshot,
    arrange, clean_name,
};

pub type Properties = HashMap<String, OwnedVariant>;

/// Most access point paths looked at: each one is a call, so the number is bounded before
/// any is made, with room for the same network seen from several access points.
pub const MAX_ACCESS_POINTS: usize = MAX_NETWORKS * 2;
/// Most interfaces looked at to find the first WiFi one.
pub const MAX_INTERFACES: usize = 32;
/// Most active connections looked at: each one is a call.
pub const MAX_ACTIVE: usize = 64;

const DEVICE_TYPE_WIFI: u32 = 2;
const PRIVACY: u32 = 0x1;
const KEY_MGMT_PSK: u32 = 0x100;
const KEY_MGMT_802_1X: u32 = 0x200;
const KEY_MGMT_SAE: u32 = 0x400;
const KEY_MGMT_OWE: u32 = 0x800;
const KEY_MGMT_OWE_TM: u32 = 0x1000;
const KEY_MGMT_SUITE_B_192: u32 = 0x2000;

fn flag(properties: &Properties, name: &str) -> bool {
    properties
        .get(name)
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

fn number<T>(properties: &Properties, name: &str) -> Option<T>
where
    T: for<'a> TryFrom<&'a Variant<'a>, Error = zbus::Error>,
{
    properties.get(name)?.downcast_ref::<T>().ok()
}

/// A property that is an object path, or the empty string when it is not one.
fn path(properties: &Properties, name: &str) -> String {
    properties
        .get(name)
        .and_then(|value| value.downcast_ref::<ObjectPath>().ok())
        .map(|path| path.to_string())
        .unwrap_or_default()
}

/// A property that is a list of object paths, cut at `limit`.
pub fn paths(properties: &Properties, name: &str, limit: usize) -> Vec<String> {
    let Some(array) = properties
        .get(name)
        .and_then(|value| value.downcast_ref::<Array>().ok())
    else {
        return vec![];
    };
    array
        .iter()
        .take(limit)
        .filter_map(|item| item.downcast_ref::<ObjectPath>().ok())
        .map(|path| path.to_string())
        .collect()
}

fn bytes(properties: &Properties, name: &str) -> Vec<u8> {
    let Some(array) = properties
        .get(name)
        .and_then(|value| value.downcast_ref::<Array>().ok())
    else {
        return vec![];
    };
    array
        .iter()
        .take(crate::model::MAX_NAME * 4)
        .filter_map(|item| item.downcast_ref::<u8>().ok())
        .collect()
}

/// The name of an access point exactly as it announces it, for a profile that must match it.
pub fn raw_ssid(properties: &Properties) -> Vec<u8> {
    bytes(properties, "Ssid")
}

/// Whether the radio is on as a program sets it, and whether a hardware switch allows it.
pub fn radio(properties: &Properties) -> (bool, bool) {
    (
        flag(properties, "WirelessEnabled"),
        flag(properties, "WirelessHardwareEnabled"),
    )
}

/// What NetworkManager last found out about reaching the internet.
pub fn connectivity(properties: &Properties) -> Connectivity {
    match number::<u32>(properties, "Connectivity") {
        Some(1) => Connectivity::None,
        Some(2) => Connectivity::Portal,
        Some(3) => Connectivity::Limited,
        Some(4) => Connectivity::Full,
        _ => Connectivity::Unknown,
    }
}

/// Whether an active connection is the hotspot of this machine, and up.
pub fn is_hotspot(properties: &Properties) -> bool {
    let named = properties
        .get("Id")
        .and_then(|v| v.downcast_ref::<&str>().ok())
        == Some(HOTSPOT_ID);
    named && number::<u32>(properties, "State") == Some(2)
}

/// The interface, if it is a WiFi one.
pub fn interface(path: &str, properties: &Properties) -> Option<Interface> {
    if number::<u32>(properties, "DeviceType")? != DEVICE_TYPE_WIFI {
        return None;
    }
    let name = properties
        .get("Interface")
        .and_then(|value| value.downcast_ref::<&str>().ok())
        .unwrap_or("");
    Some(Interface {
        path: path.to_owned(),
        name: clean_name(name.as_bytes()),
        state: link_state(number::<u32>(properties, "State").unwrap_or(0)),
    })
}

fn link_state(code: u32) -> LinkState {
    match code {
        30 | 110 | 120 => LinkState::Disconnected,
        40..=90 => LinkState::Connecting,
        100 => LinkState::Connected,
        _ => LinkState::Unavailable,
    }
}

/// The access point as a network; `None` when it hides its name, as there is nothing to
/// call it by.
pub fn network(path: &str, properties: &Properties, active_path: &str) -> Option<Network> {
    let ssid = clean_name(&bytes(properties, "Ssid"));
    if ssid.is_empty() {
        return None;
    }
    Some(Network {
        path: path.to_owned(),
        ssid,
        strength: number::<u8>(properties, "Strength").unwrap_or(0).min(100),
        security: security(
            number(properties, "Flags").unwrap_or(0),
            number(properties, "WpaFlags").unwrap_or(0),
            number(properties, "RsnFlags").unwrap_or(0),
        ),
        frequency_mhz: number(properties, "Frequency").unwrap_or(0),
        active: !active_path.is_empty() && path == active_path,
        saved: None,
        saved_uuid: None,
    })
}

/// What a saved profile holds, by section (`connection`, `802-11-wireless`...).
pub type Settings = HashMap<String, Properties>;

/// Most saved profiles looked at: each one is a call, so the number is bounded first.
pub const MAX_PROFILES: usize = 512;

/// The name a profile was given (the `id` of its connection).
pub fn profile_id(settings: &Settings) -> Option<&str> {
    settings
        .get("connection")?
        .get("id")?
        .downcast_ref::<&str>()
        .ok()
}

/// The uuid of a profile, which stays with it when its object path is handed out again.
pub fn profile_uuid(settings: &Settings) -> Option<String> {
    let uuid = settings.get("connection")?.get("uuid")?;
    uuid.downcast_ref::<&str>().ok().map(str::to_owned)
}

/// A saved profile: where it is now and who it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub path: String,
    pub uuid: Option<String>,
}

/// The name and the saved profile, when it is one of a WiFi network.
pub fn profile(path: &str, settings: &Settings) -> Option<(String, Saved)> {
    let kind = settings
        .get("connection")?
        .get("type")?
        .downcast_ref::<&str>()
        .ok()?;
    if kind != "802-11-wireless" {
        return None;
    }
    let wireless = settings.get("802-11-wireless")?;
    // A hotspot of ours is not a network to join: it is this machine being one.
    if wireless
        .get("mode")
        .and_then(|v| v.downcast_ref::<&str>().ok())
        == Some("ap")
    {
        return None;
    }
    let ssid = clean_name(&bytes(wireless, "ssid"));
    let saved = Saved {
        path: path.to_owned(),
        uuid: profile_uuid(settings),
    };
    (!ssid.is_empty()).then_some((ssid, saved))
}

fn security(flags: u32, wpa: u32, rsn: u32) -> Security {
    if rsn & KEY_MGMT_SUITE_B_192 != 0 {
        Security::Wpa3Enterprise
    } else if (wpa | rsn) & KEY_MGMT_802_1X != 0 {
        Security::Enterprise
    } else if rsn & (KEY_MGMT_OWE | KEY_MGMT_OWE_TM) != 0 {
        Security::Owe
    } else if rsn & KEY_MGMT_SAE != 0 {
        Security::Wpa3
    } else if rsn & KEY_MGMT_PSK != 0 {
        Security::Wpa2
    } else if wpa & KEY_MGMT_PSK != 0 {
        Security::Wpa
    } else if flags & PRIVACY != 0 {
        Security::Wep
    } else {
        Security::Open
    }
}

/// The path of the access point the interface is connected to, from its wireless
/// properties.
pub fn active_access_point(wireless: &Properties) -> String {
    path(wireless, "ActiveAccessPoint")
}

/// The state of WiFi from what was read; `profiles` maps a name to its saved profile.
pub fn snapshot(
    radio: &Properties,
    interface: Option<Interface>,
    mut networks: Vec<Network>,
    profiles: &HashMap<String, Saved>,
) -> Snapshot {
    let (enabled, hardware_enabled) = self::radio(radio);
    for network in &mut networks {
        let saved = profiles.get(&network.ssid);
        network.saved = saved.map(|saved| saved.path.clone());
        network.saved_uuid = saved.and_then(|saved| saved.uuid.clone());
    }
    Snapshot {
        enabled,
        hardware_enabled,
        interface,
        networks: arrange(networks),
        connectivity: connectivity(radio),
        hotspot: false,
        keyring_open: false,
    }
}

#[cfg(test)]
mod tests;
