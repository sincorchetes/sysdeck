//! What an interface has now, from the IP configuration NetworkManager gives it
//! (`IP4Config` and `IP6Config`): its addresses with their prefix, its gateway and its
//! name servers, as text. The panels that list interfaces share it.
//!
//! What NetworkManager sends is untrusted: an entry that is not an address of the family,
//! or has an impossible prefix, is left out, and every list is cut at the limit.

use std::{
    collections::HashMap,
    net::{Ipv4Addr, Ipv6Addr},
};

use zbus::{Array, OwnedVariant};

use crate::netconf::Family;

pub type Properties = HashMap<String, OwnedVariant>;

/// What an IP configuration says, as text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IpState {
    /// With their prefix, as `192.168.1.5/24`.
    pub addresses: Vec<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
}

fn text<'a>(properties: &'a Properties, name: &str) -> Option<&'a str> {
    properties.get(name)?.downcast_ref::<&str>().ok()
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

/// Reads the addresses and the gateway, which are alike in both families.
fn state<A: Family>(config: &Properties, servers: &[A], limit: usize) -> IpState {
    let addresses = dicts(config, "AddressData", limit)
        .iter()
        .filter_map(|entry| {
            let address = text(entry, "address")?.parse::<A>().ok()?;
            let prefix = entry
                .get("prefix")?
                .downcast_ref::<u32>()
                .ok()
                .filter(|p| *p <= u32::from(A::BITS))?;
            Some(format!("{address}/{prefix}"))
        })
        .collect();
    IpState {
        addresses,
        gateway: text(config, "Gateway")
            .and_then(|g| g.parse::<A>().ok())
            .map(|g| g.to_string()),
        dns: servers.iter().map(ToString::to_string).collect(),
    }
}

/// What an `IP4Config` says; no more than `limit` addresses and name servers.
pub fn ipv4(config: &Properties, limit: usize) -> IpState {
    let servers: Vec<Ipv4Addr> = dicts(config, "NameserverData", limit)
        .iter()
        .filter_map(|entry| text(entry, "address")?.parse().ok())
        .collect();
    state(config, &servers, limit)
}

/// What an `IP6Config` says. Its name servers are a list of 16-byte addresses
/// (`Nameservers`), read the way a profile's are.
pub fn ipv6(config: &Properties, limit: usize) -> IpState {
    let mut section = Properties::new();
    if let Some(value) = config.get("Nameservers").and_then(|v| v.try_clone().ok()) {
        section.insert("dns".to_owned(), value);
    }
    let servers = Ipv6Addr::dns_from_section(&section, limit);
    state(config, &servers, limit)
}

#[cfg(test)]
mod tests;
