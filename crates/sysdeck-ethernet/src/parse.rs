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

use crate::model::{
    Link, LinkKind, LinkState, MAX_ADDRESSES, MAX_LINKS, Profile, ProfileKind, clean,
};

pub type Properties = HashMap<String, OwnedVariant>;
/// What a saved profile holds, by section (`connection`, `802-3-ethernet`...).
pub type Settings = HashMap<String, Properties>;

/// Most interfaces looked at, and most saved profiles: each is a call.
pub const MAX_DEVICES: usize = 64;
pub const MAX_PROFILES: usize = 512;

const DEVICE_TYPE_ETHERNET: u32 = 1;
const DEVICE_TYPE_BOND: u32 = 10;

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

/// The interface, if it is a wired one or a bond. The addresses are read apart, from its
/// IP configuration, and so are the members of a bond. `wired` is what the `Wired` (or
/// `Bond`) interface of the device says.
pub fn link(path: &str, device: &Properties, wired: &Properties) -> Option<Link> {
    let kind = match number::<u32>(device, "DeviceType")? {
        DEVICE_TYPE_ETHERNET => LinkKind::Wired,
        DEVICE_TYPE_BOND => LinkKind::Bond,
        _ => return None,
    };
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
        kind,
        members: vec![],
        bond_mode: None,
        master: None,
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

/// The paths of the interfaces in a bond, from its `Slaves`, cut at the limit.
pub fn slaves(bond: &Properties) -> Vec<String> {
    let Some(list) = bond
        .get("Slaves")
        .and_then(|value| value.downcast_ref::<zbus::Array>().ok())
    else {
        return vec![];
    };
    list.iter()
        .take(MAX_LINKS)
        .filter_map(|item| item.downcast_ref::<ObjectPath>().ok())
        .map(|path| path.to_string())
        .collect()
}

/// A saved wired or bond profile, with the interface it is tied to when it is tied to
/// one, the bond it makes the interface a member of, and the mode of a bond.
pub fn profile(path: &str, settings: &Settings) -> Option<Profile> {
    let connection = settings.get("connection")?;
    let kind = match text(connection, "type")? {
        "802-3-ethernet" => ProfileKind::Wired,
        "bond" => ProfileKind::Bond,
        _ => return None,
    };
    let member_of_a_bond = text(connection, "slave-type") == Some("bond");
    Some(Profile {
        kind,
        interface: text(connection, "interface-name")
            .filter(|name| !name.is_empty())
            .map(clean),
        path: path.to_owned(),
        master: text(connection, "master")
            .filter(|master| member_of_a_bond && !master.is_empty())
            .map(clean),
        bond_mode: bond_mode(settings),
    })
}

/// The mode a bond profile asks for, from the options of its `bond` section.
fn bond_mode(settings: &Settings) -> Option<String> {
    let options = settings.get("bond")?.get("options")?.try_clone().ok()?;
    let options = HashMap::<String, String>::try_from(options).ok()?;
    options.get("mode").map(|mode| clean(mode))
}

#[cfg(test)]
mod bond_tests;
#[cfg(test)]
mod tests;
