//! Turns the properties NetworkManager answers with into the panel's own model.
//!
//! Everything in the answer is untrusted: names and addresses are text from outside, and a
//! busy machine sends more interfaces than the panel can show. So text is cleaned, an
//! address must really be one, counts are bounded, and a property of the wrong type is
//! left out, never a panic.

use std::{collections::HashMap, net::Ipv4Addr};

use zbus::{ObjectPath, OwnedVariant, Variant};

use crate::model::{Link, LinkState, MAX_ADDRESSES, Profile, clean};

pub type Properties = HashMap<String, OwnedVariant>;
/// What a saved profile holds, by section (`connection`, `802-3-ethernet`...).
pub type Settings = HashMap<String, Properties>;

/// Most interfaces looked at, and most saved profiles: each is a call.
pub const MAX_DEVICES: usize = 64;
pub const MAX_PROFILES: usize = 512;

const DEVICE_TYPE_ETHERNET: u32 = 1;

fn number<T>(properties: &Properties, name: &str) -> Option<T>
where
    T: for<'a> TryFrom<&'a Variant<'a>, Error = zbus::Error>,
{
    properties.get(name)?.downcast_ref::<T>().ok()
}

fn text<'a>(properties: &'a Properties, name: &str) -> Option<&'a str> {
    properties.get(name)?.downcast_ref::<&str>().ok()
}

/// A property that is an object path, or the empty string when it is not one.
pub fn path(properties: &Properties, name: &str) -> String {
    properties
        .get(name)
        .and_then(|value| value.downcast_ref::<ObjectPath>().ok())
        .map(|path| path.to_string())
        .unwrap_or_default()
}

/// A property that is a list of dictionaries (`aa{sv}`), cut at `limit`.
fn dicts(properties: &Properties, name: &str, limit: usize) -> Vec<Properties> {
    let Some(array) = properties
        .get(name)
        .and_then(|value| value.downcast_ref::<zbus::Array>().ok())
    else {
        return vec![];
    };
    array
        .iter()
        .take(limit)
        .filter_map(|item| Properties::try_from(item.try_to_owned().ok()?).ok())
        .collect()
}

fn link_state(code: u32) -> LinkState {
    match code {
        30 | 110 | 120 => LinkState::Disconnected,
        40..=90 => LinkState::Connecting,
        100 => LinkState::Connected,
        _ => LinkState::Unavailable,
    }
}

/// The interface, if it is a wired one. The addresses are read apart, from its IP
/// configuration.
pub fn link(path: &str, device: &Properties, wired: &Properties) -> Option<Link> {
    if number::<u32>(device, "DeviceType")? != DEVICE_TYPE_ETHERNET {
        return None;
    }
    Some(Link {
        path: path.to_owned(),
        name: clean(text(device, "Interface").unwrap_or("")),
        state: link_state(number(device, "State").unwrap_or(0)),
        carrier: wired
            .get("Carrier")
            .and_then(|v| v.downcast_ref::<bool>().ok())
            .unwrap_or(false),
        speed_mbps: number::<u32>(wired, "Speed").filter(|speed| *speed > 0),
        mac: clean(text(wired, "HwAddress").unwrap_or("")),
        addresses: vec![],
        gateway: None,
        dns: vec![],
        profile: None,
    })
}

/// Where the IPv4 configuration of an interface is, or empty when it has none.
pub fn ip_config_path(device: &Properties) -> String {
    let found = path(device, "Ip4Config");
    if found == "/" { String::new() } else { found }
}

/// Fills in what the IPv4 configuration says. An address that is not one is left out.
pub fn apply_ip(link: &mut Link, config: &Properties) {
    link.addresses = dicts(config, "AddressData", MAX_ADDRESSES)
        .iter()
        .filter_map(|entry| {
            let address = address(entry)?;
            let prefix = number::<u32>(entry, "prefix").filter(|p| *p <= 32)?;
            Some(format!("{address}/{prefix}"))
        })
        .collect();
    link.gateway = text(config, "Gateway")
        .and_then(|g| g.parse::<Ipv4Addr>().ok())
        .map(|g| g.to_string());
    link.dns = dicts(config, "NameserverData", MAX_ADDRESSES)
        .iter()
        .filter_map(address)
        .map(|a| a.to_string())
        .collect();
}

fn address(entry: &Properties) -> Option<Ipv4Addr> {
    text(entry, "address")?.parse().ok()
}

/// A saved wired profile, with the interface it is tied to when it is tied to one.
pub fn profile(path: &str, settings: &Settings) -> Option<Profile> {
    let connection = settings.get("connection")?;
    if text(connection, "type")? != "802-3-ethernet" {
        return None;
    }
    Some(Profile {
        interface: text(connection, "interface-name")
            .filter(|name| !name.is_empty())
            .map(clean),
        path: path.to_owned(),
    })
}

#[cfg(test)]
mod tests;
