//! How IPv4 settings look in a NetworkManager profile (the `ipv4` section of its
//! settings), in both directions.
//!
//! What NetworkManager sends is untrusted: an entry of the wrong type or with a bad value
//! is left out, and every list is bounded.

use std::{collections::HashMap, net::Ipv4Addr};

use zbus::{Array, OwnedVariant, Variant};

use super::{
    model::{Cidr, Ipv4Settings, MAX_ADDRESSES, MAX_DNS, MAX_ROUTES, Method, Route},
    validate::{ConfigError, validate},
};

pub type Section = HashMap<String, OwnedVariant>;
/// A profile's settings, by section (`connection`, `ipv4`, `802-3-ethernet`...).
pub type Settings = HashMap<String, Section>;

/// The keys of the `ipv4` section this code owns. Others (a host name for DHCP, a route
/// metric...) are left as they were.
const MANAGED: [&str; 10] = [
    "method",
    "address-data",
    "addresses",
    "gateway",
    "dns",
    "dns-data",
    "route-data",
    "routes",
    "ignore-auto-dns",
    "never-default",
];

/// Why a profile cannot be changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    Invalid(ConfigError),
    /// The profile logs in (802.1X), whose secrets this code does not handle.
    NeedsLogin,
}

fn text<'a>(section: &'a Section, name: &str) -> Option<&'a str> {
    section.get(name)?.downcast_ref::<&str>().ok()
}

fn number<T>(section: &Section, name: &str) -> Option<T>
where
    T: for<'a> TryFrom<&'a Variant<'a>, Error = zbus::Error>,
{
    section.get(name)?.downcast_ref::<T>().ok()
}

fn flag(section: &Section, name: &str) -> bool {
    number::<bool>(section, name).unwrap_or(false)
}

fn array<'a>(section: &'a Section, name: &str) -> Option<Array<'a>> {
    section.get(name)?.downcast_ref::<Array>().ok()
}

/// A list of dictionaries (`aa{sv}`), cut at `limit`.
fn dicts(section: &Section, name: &str, limit: usize) -> Vec<Section> {
    let Some(list) = array(section, name) else {
        return vec![];
    };
    list.iter()
        .take(limit)
        .filter_map(|item| Section::try_from(item.try_to_owned().ok()?).ok())
        .collect()
}

fn ip(section: &Section, name: &str) -> Option<Ipv4Addr> {
    text(section, name)?.parse().ok()
}

fn cidr(entry: &Section, address: &str) -> Option<Cidr> {
    let prefix = number::<u32>(entry, "prefix").and_then(|p| u8::try_from(p).ok())?;
    (prefix <= 32).then_some(Cidr {
        address: ip(entry, address)?,
        prefix,
    })
}

/// The name servers: `dns` (numbers, in network order) or, failing that, `dns-data`.
fn name_servers(section: &Section) -> Vec<Ipv4Addr> {
    let legacy: Vec<Ipv4Addr> = array(section, "dns")
        .map(|list| {
            list.iter()
                .take(MAX_DNS)
                .filter_map(|n| n.downcast_ref::<u32>().ok())
                .map(|n| Ipv4Addr::from(n.to_ne_bytes()))
                .collect()
        })
        .unwrap_or_default();
    if !legacy.is_empty() {
        return legacy;
    }
    array(section, "dns-data")
        .map(|list| {
            list.iter()
                .take(MAX_DNS)
                .filter_map(|s| s.downcast_ref::<&str>().ok()?.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// What the profile says about IPv4; a profile with no `ipv4` section is automatic.
pub fn read_ipv4(settings: &Settings) -> Ipv4Settings {
    let Some(section) = settings.get("ipv4") else {
        return Ipv4Settings::default();
    };
    let routes = dicts(section, "route-data", MAX_ROUTES)
        .iter()
        .filter_map(|entry| {
            Some(Route {
                destination: cidr(entry, "dest")?,
                next_hop: ip(entry, "next-hop")?,
                metric: number(entry, "metric"),
            })
        })
        .collect();
    Ipv4Settings {
        method: text(section, "method")
            .and_then(Method::from_name)
            .unwrap_or_default(),
        addresses: dicts(section, "address-data", MAX_ADDRESSES)
            .iter()
            .filter_map(|entry| cidr(entry, "address"))
            .collect(),
        gateway: ip(section, "gateway"),
        dns: name_servers(section),
        ignore_auto_dns: flag(section, "ignore-auto-dns"),
        routes,
        never_default: flag(section, "never-default"),
    }
}

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

fn entry(pairs: Vec<(&str, OwnedVariant)>) -> Section {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// The profile with its IPv4 section replaced by `ipv4`. Nothing is built from settings
/// that do not pass [`validate`].
pub fn write_ipv4(mut settings: Settings, ipv4: &Ipv4Settings) -> Result<Settings, EditError> {
    validate(ipv4).map_err(EditError::Invalid)?;
    if settings.contains_key("802-1x") {
        return Err(EditError::NeedsLogin);
    }
    let mut section = settings.remove("ipv4").unwrap_or_default();
    section.retain(|key, _| !MANAGED.contains(&key.as_str()));
    section.insert("method".into(), owned(ipv4.method.name().to_owned()));
    if !ipv4.addresses.is_empty() {
        let addresses: Vec<Section> = ipv4
            .addresses
            .iter()
            .map(|c| {
                entry(vec![
                    ("address", owned(c.address.to_string())),
                    ("prefix", owned(u32::from(c.prefix))),
                ])
            })
            .collect();
        section.insert("address-data".into(), owned(addresses));
    }
    if let Some(gateway) = ipv4.gateway {
        section.insert("gateway".into(), owned(gateway.to_string()));
    }
    if !ipv4.dns.is_empty() {
        let dns: Vec<u32> = ipv4
            .dns
            .iter()
            .map(|d| u32::from_ne_bytes(d.octets()))
            .collect();
        section.insert("dns".into(), owned(dns));
    }
    if !ipv4.routes.is_empty() {
        section.insert("route-data".into(), owned(route_entries(&ipv4.routes)));
    }
    section.insert("ignore-auto-dns".into(), owned(ipv4.ignore_auto_dns));
    section.insert("never-default".into(), owned(ipv4.never_default));
    settings.insert("ipv4".into(), section);
    Ok(settings)
}

fn route_entries(routes: &[Route]) -> Vec<Section> {
    routes
        .iter()
        .map(|route| {
            let mut pairs = vec![
                ("dest", owned(route.destination.address.to_string())),
                ("prefix", owned(u32::from(route.destination.prefix))),
                ("next-hop", owned(route.next_hop.to_string())),
            ];
            if let Some(metric) = route.metric {
                pairs.push(("metric", owned(metric)));
            }
            entry(pairs)
        })
        .collect()
}

#[cfg(test)]
mod tests;
