//! What makes IP settings acceptable. Checked before anything is sent to NetworkManager,
//! so a mistake is told to the user and never reaches the machine's network.

use std::net::IpAddr;

use super::{
    family::Family,
    model::{IpSettings, MAX_ADDRESSES, MAX_DNS, MAX_ROUTES, Method},
};

/// Why settings were refused. The panels turn each into a sentence in their own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// A manual configuration needs at least one address.
    NoAddress,
    /// Addresses and a gateway only make sense with the manual method.
    NotManual,
    /// A method that does not exist for this family (DHCPv6 for IPv4, for example).
    BadMethod,
    TooMany(Kind),
    /// A prefix outside 1 to the size of an address.
    BadPrefix(u8),
    /// An address nobody can have: unspecified, loopback, multicast or broadcast.
    Unusable(IpAddr),
    /// The gateway is one of the machine's own addresses.
    GatewayIsOwn(IpAddr),
    /// The gateway cannot be reached directly from any of the addresses.
    GatewayOffLink(IpAddr),
    /// A route destination with host bits set (`10.1.0.1/16`), or the default route.
    BadDestination,
}

/// Which list was too long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Addresses,
    Dns,
    Routes,
}

fn usable<A: Family>(address: A) -> Result<(), ConfigError> {
    if address.usable() {
        Ok(())
    } else {
        Err(ConfigError::Unusable(address.into()))
    }
}

pub fn validate<A: Family>(settings: &IpSettings<A>) -> Result<(), ConfigError> {
    if !A::METHODS.contains(&settings.method) {
        return Err(ConfigError::BadMethod);
    }
    let manual = settings.method == Method::Manual;
    if !manual && (!settings.addresses.is_empty() || settings.gateway.is_some()) {
        return Err(ConfigError::NotManual);
    }
    if manual && settings.addresses.is_empty() {
        return Err(ConfigError::NoAddress);
    }
    for (kind, length, most) in [
        (Kind::Addresses, settings.addresses.len(), MAX_ADDRESSES),
        (Kind::Dns, settings.dns.len(), MAX_DNS),
        (Kind::Routes, settings.routes.len(), MAX_ROUTES),
    ] {
        if length > most {
            return Err(ConfigError::TooMany(kind));
        }
    }
    addresses(settings)?;
    settings.dns.iter().try_for_each(|dns| usable(*dns))?;
    routes(settings)
}

fn addresses<A: Family>(settings: &IpSettings<A>) -> Result<(), ConfigError> {
    for cidr in &settings.addresses {
        if !(1..=A::BITS).contains(&cidr.prefix) {
            return Err(ConfigError::BadPrefix(cidr.prefix));
        }
        usable(cidr.address)?;
    }
    let Some(gateway) = settings.gateway else {
        return Ok(());
    };
    usable(gateway)?;
    if settings.addresses.iter().any(|c| c.address == gateway) {
        return Err(ConfigError::GatewayIsOwn(gateway.into()));
    }
    let reachable =
        gateway.is_link_local() || settings.addresses.iter().any(|c| c.contains(gateway));
    if reachable {
        Ok(())
    } else {
        Err(ConfigError::GatewayOffLink(gateway.into()))
    }
}

fn routes<A: Family>(settings: &IpSettings<A>) -> Result<(), ConfigError> {
    for route in &settings.routes {
        let destination = route.destination;
        if !(1..=A::BITS).contains(&destination.prefix) || !destination.is_network() {
            return Err(ConfigError::BadDestination);
        }
        usable(route.next_hop)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
