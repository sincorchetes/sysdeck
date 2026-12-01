//! Turns the properties NetworkManager answers with into the panel's own model.
//!
//! Everything in the answer is untrusted: names and addresses are text from outside, and a
//! busy machine sends more interfaces than the panel can show. So text is cleaned, an
//! address must really be one, counts are bounded, and a property of the wrong type is
//! left out, never a panic.

use std::{
    collections::HashMap,
    net::{Ipv4Addr, Ipv6Addr},
};

use sysdeck_core::netconf::Family;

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
        addresses6: vec![],
        gateway6: None,
        dns6: vec![],
        profile: None,
    })
}

/// Where the IP configuration of an interface is (`Ip4Config` or `Ip6Config`), or empty
/// when it has none.
pub fn ip_config_path(device: &Properties, property: &str) -> String {
    let found = path(device, property);
    if found == "/" { String::new() } else { found }
}

/// What an IP configuration says, as text: the addresses with their prefix, the gateway
/// and the name servers.
struct Addressing {
    addresses: Vec<String>,
    gateway: Option<String>,
    dns: Vec<String>,
}

/// Reads the addresses and the gateway, which are alike in both families. What is not an
/// address of the family, or has an impossible prefix, is left out.
fn addressing<A: Family>(config: &Properties, servers: &[A]) -> Addressing {
    let addresses = dicts(config, "AddressData", MAX_ADDRESSES)
        .iter()
        .filter_map(|entry| {
            let address = text(entry, "address")?.parse::<A>().ok()?;
            let prefix = number::<u32>(entry, "prefix").filter(|p| *p <= u32::from(A::BITS))?;
            Some(format!("{address}/{prefix}"))
        })
        .collect();
    Addressing {
        addresses,
        gateway: text(config, "Gateway")
            .and_then(|g| g.parse::<A>().ok())
            .map(|g| g.to_string()),
        dns: servers.iter().map(ToString::to_string).collect(),
    }
}

/// Fills in what the IPv4 configuration says.
pub fn apply_ip(link: &mut Link, config: &Properties) {
    let servers: Vec<Ipv4Addr> = dicts(config, "NameserverData", MAX_ADDRESSES)
        .iter()
        .filter_map(|entry| text(entry, "address")?.parse().ok())
        .collect();
    let found = addressing(config, &servers);
    (link.addresses, link.gateway, link.dns) = (found.addresses, found.gateway, found.dns);
}

/// Fills in what the IPv6 configuration says. Its name servers are a list of 16-byte
/// addresses (`Nameservers`), read the way a profile's are.
pub fn apply_ip6(link: &mut Link, config: &Properties) {
    let mut section = Properties::new();
    if let Some(value) = config.get("Nameservers").and_then(|v| v.try_clone().ok()) {
        section.insert("dns".to_owned(), value);
    }
    let servers = Ipv6Addr::dns_from_section(&section, MAX_ADDRESSES);
    let found = addressing(config, &servers);
    (link.addresses6, link.gateway6, link.dns6) = (found.addresses, found.gateway, found.dns);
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
