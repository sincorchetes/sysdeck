//! Turns what NetworkManager answers into the panel's own model.
//!
//! Everything in the answer is untrusted: the name of a profile and the plugin it names
//! are chosen by whoever saved it. So text is cleaned, counts are bounded, and a property
//! of the wrong type is left out, never a panic.

use std::{collections::HashMap, net::IpAddr};

use zbus::{Array, ObjectPath, OwnedVariant};

use crate::model::{Kind, MAX_ADDRESSES, Vpn, VpnState, clean};

pub type Properties = HashMap<String, OwnedVariant>;
/// What a saved profile holds, by section (`connection`, `vpn`...).
pub type Settings = HashMap<String, Properties>;

/// Most profiles and active connections looked at: each one is a call.
pub const MAX_PROFILES: usize = 512;
pub const MAX_ACTIVE: usize = 64;

fn text<'a>(section: &'a Properties, name: &str) -> Option<&'a str> {
    section.get(name)?.downcast_ref::<&str>().ok()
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
    let Some(list) = properties
        .get(name)
        .and_then(|value| value.downcast_ref::<Array>().ok())
    else {
        return vec![];
    };
    list.iter()
        .take(limit)
        .filter_map(|item| item.downcast_ref::<ObjectPath>().ok())
        .map(|path| path.to_string())
        .collect()
}

/// The kind of VPN a profile is, if it is one: of type `wireguard`, or of type `vpn` with
/// the plugin it names (`org.freedesktop.NetworkManager.openvpn`).
fn kind(settings: &Settings) -> Option<Kind> {
    let connection = settings.get("connection")?;
    match text(connection, "type")? {
        "wireguard" => Some(Kind::WireGuard),
        "vpn" => {
            let service = text(settings.get("vpn")?, "service-type").unwrap_or("");
            let plugin = service.rsplit('.').next().unwrap_or("");
            Some(match plugin {
                "openvpn" => Kind::OpenVpn,
                other => Kind::Other(clean(other)),
            })
        }
        _ => None,
    }
}

/// A saved VPN profile, not connected until `with_connection` says so.
pub fn profile(path: &str, settings: &Settings) -> Option<Vpn> {
    let name = clean(text(settings.get("connection")?, "id").unwrap_or(""));
    Some(Vpn {
        profile: path.to_owned(),
        name: if name.is_empty() { clean(path) } else { name },
        kind: kind(settings)?,
        state: VpnState::Inactive,
        active: None,
        addresses: vec![],
        uuid: text(settings.get("connection")?, "uuid").map(str::to_owned),
    })
}

/// A property that is a list of dictionaries (`aa{sv}`), cut at `limit`.
fn dicts(properties: &Properties, name: &str, limit: usize) -> Vec<Properties> {
    let Some(array) = properties
        .get(name)
        .and_then(|value| value.downcast_ref::<Array>().ok())
    else {
        return vec![];
    };
    array
        .iter()
        .take(limit)
        .filter_map(|item| Properties::try_from(item.try_to_owned().ok()?).ok())
        .collect()
}

/// Where the IP configurations of an active connection are (`Ip4Config`, `Ip6Config`):
/// the ones it has.
pub fn ip_config_paths(active: &Properties) -> Vec<String> {
    ["Ip4Config", "Ip6Config"]
        .iter()
        .map(|name| path(active, name))
        .filter(|found| !found.is_empty() && found != "/")
        .collect()
}

/// The addresses an IP configuration gives, with their prefix. What is not an address, has
/// an impossible prefix or is IPv6 link-local (every interface has one, and it says nothing
/// about the VPN) is left out.
pub fn addresses(config: &Properties) -> Vec<String> {
    dicts(config, "AddressData", MAX_ADDRESSES)
        .iter()
        .filter_map(|entry| {
            let address: IpAddr = text(entry, "address")?.parse().ok()?;
            let prefix = entry.get("prefix")?.downcast_ref::<u32>().ok()?;
            let (bits, local) = match address {
                IpAddr::V4(_) => (32, false),
                IpAddr::V6(v6) => (128, v6.segments()[0] & 0xffc0 == 0xfe80),
            };
            (prefix <= bits && !local).then(|| format!("{address}/{prefix}"))
        })
        .collect()
}

fn state(code: u32) -> VpnState {
    match code {
        1 => VpnState::Connecting,
        2 => VpnState::Connected,
        3 => VpnState::Disconnecting,
        _ => VpnState::Inactive,
    }
}

/// An active connection that is a VPN: the profile it is of, its own path (given) and its
/// state. Others (an Ethernet or WiFi connection) are `None`.
pub fn active(path: &str, properties: &Properties) -> Option<(String, String, VpnState)> {
    if !matches!(text(properties, "Type")?, "vpn" | "wireguard") {
        return None;
    }
    let profile = self::path(properties, "Connection");
    let code = properties.get("State")?.downcast_ref::<u32>().ok()?;
    (!profile.is_empty()).then(|| (profile, path.to_owned(), state(code)))
}

#[cfg(test)]
mod tests;
