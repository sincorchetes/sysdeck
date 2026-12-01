//! How IP settings look in a NetworkManager profile (the `ipv4` and `ipv6` sections of its
//! settings), in both directions.
//!
//! What NetworkManager sends is untrusted: an entry of the wrong type or with a bad value
//! is left out, and every list is bounded.

use std::collections::HashMap;

use zbus::{Array, OwnedVariant, Variant};

use super::{
    family::Family,
    model::{Cidr, IpConfig, IpSettings, MAX_ADDRESSES, MAX_DNS, MAX_ROUTES, Method, Route},
    validate::{ConfigError, validate},
};

pub type Section = HashMap<String, OwnedVariant>;
/// A profile's settings, by section (`connection`, `ipv4`, `802-3-ethernet`...).
pub type Settings = HashMap<String, Section>;

/// The keys of an IP section this code owns. Others (a host name for DHCP, a route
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

/// A list of dictionaries (`aa{sv}`), cut at `limit`.
fn dicts(section: &Section, name: &str, limit: usize) -> Vec<Section> {
    let Some(list) = section
        .get(name)
        .and_then(|value| value.downcast_ref::<Array>().ok())
    else {
        return vec![];
    };
    list.iter()
        .take(limit)
        .filter_map(|item| Section::try_from(item.try_to_owned().ok()?).ok())
        .collect()
}

fn ip<A: Family>(section: &Section, name: &str) -> Option<A> {
    text(section, name)?.parse().ok()
}

fn cidr<A: Family>(entry: &Section, address: &str) -> Option<Cidr<A>> {
    let prefix = number::<u32>(entry, "prefix").and_then(|p| u8::try_from(p).ok())?;
    (prefix <= A::BITS).then_some(Cidr {
        address: ip(entry, address)?,
        prefix,
    })
}

/// What the profile says about one family; a profile with no such section is automatic.
pub fn read_ip<A: Family>(settings: &Settings) -> IpSettings<A> {
    let Some(section) = settings.get(A::SECTION) else {
        return IpSettings::default();
    };
    IpSettings {
        method: text(section, "method")
            .and_then(Method::from_name)
            .unwrap_or_default(),
        addresses: dicts(section, "address-data", MAX_ADDRESSES)
            .iter()
            .filter_map(|entry| cidr(entry, "address"))
            .collect(),
        gateway: ip(section, "gateway"),
        dns: A::dns_from_section(section, MAX_DNS),
        ignore_auto_dns: flag(section, "ignore-auto-dns"),
        routes: dicts(section, "route-data", MAX_ROUTES)
            .iter()
            .filter_map(|entry| {
                Some(Route {
                    destination: cidr(entry, "dest")?,
                    next_hop: ip(entry, "next-hop")?,
                    metric: number(entry, "metric"),
                })
            })
            .collect(),
        never_default: flag(section, "never-default"),
    }
}

/// What the profile says about IPv4 and IPv6.
pub fn read_config(settings: &Settings) -> IpConfig {
    IpConfig {
        v4: read_ip(settings),
        v6: read_ip(settings),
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

/// The profile with the section of one family replaced by `ip`. Nothing is built from
/// settings that do not pass [`validate`].
pub fn write_ip<A: Family>(
    mut settings: Settings,
    ip: &IpSettings<A>,
) -> Result<Settings, EditError> {
    validate(ip).map_err(EditError::Invalid)?;
    if settings.contains_key("802-1x") {
        return Err(EditError::NeedsLogin);
    }
    let mut section = settings.remove(A::SECTION).unwrap_or_default();
    section.retain(|key, _| !MANAGED.contains(&key.as_str()));
    section.insert("method".into(), owned(ip.method.name().to_owned()));
    if !ip.addresses.is_empty() {
        let addresses: Vec<Section> = ip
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
    if let Some(gateway) = ip.gateway {
        section.insert("gateway".into(), owned(gateway.to_string()));
    }
    if !ip.dns.is_empty() {
        section.insert("dns".into(), A::dns_to_variant(&ip.dns));
    }
    if !ip.routes.is_empty() {
        section.insert("route-data".into(), owned(route_entries(&ip.routes)));
    }
    section.insert("ignore-auto-dns".into(), owned(ip.ignore_auto_dns));
    section.insert("never-default".into(), owned(ip.never_default));
    settings.insert(A::SECTION.into(), section);
    Ok(settings)
}

/// The profile with both families replaced. Both are checked before either is written.
pub fn write_config(settings: Settings, config: &IpConfig) -> Result<Settings, EditError> {
    validate(&config.v4).map_err(EditError::Invalid)?;
    validate(&config.v6).map_err(EditError::Invalid)?;
    write_ip(write_ip(settings, &config.v4)?, &config.v6)
}

fn route_entries<A: Family>(routes: &[Route<A>]) -> Vec<Section> {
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
