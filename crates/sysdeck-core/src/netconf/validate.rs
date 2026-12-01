//! What makes IPv4 settings acceptable. Checked before anything is sent to NetworkManager,
//! so a mistake is told to the user and never reaches the machine's network.

use std::net::Ipv4Addr;

use super::model::{Ipv4Settings, MAX_ADDRESSES, MAX_DNS, MAX_ROUTES, Method};

/// Why settings were refused. The panels turn each into a sentence in their own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// A manual configuration needs at least one address.
    NoAddress,
    /// Addresses and a gateway only make sense with the manual method.
    NotManual,
    TooMany(Kind),
    /// A prefix outside 1 to 32.
    BadPrefix(u8),
    /// An address nobody can have: unspecified, loopback, multicast or broadcast.
    Unusable(Ipv4Addr),
    /// The gateway is one of the machine's own addresses.
    GatewayIsOwn(Ipv4Addr),
    /// The gateway cannot be reached directly from any of the addresses.
    GatewayOffLink(Ipv4Addr),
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

fn usable(address: Ipv4Addr) -> Result<(), ConfigError> {
    let unusable = address.is_unspecified()
        || address.is_loopback()
        || address.is_multicast()
        || address.is_broadcast();
    if unusable {
        Err(ConfigError::Unusable(address))
    } else {
        Ok(())
    }
}

pub fn validate(settings: &Ipv4Settings) -> Result<(), ConfigError> {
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

fn addresses(settings: &Ipv4Settings) -> Result<(), ConfigError> {
    for cidr in &settings.addresses {
        if !(1..=32).contains(&cidr.prefix) {
            return Err(ConfigError::BadPrefix(cidr.prefix));
        }
        usable(cidr.address)?;
    }
    let Some(gateway) = settings.gateway else {
        return Ok(());
    };
    usable(gateway)?;
    if settings.addresses.iter().any(|c| c.address == gateway) {
        return Err(ConfigError::GatewayIsOwn(gateway));
    }
    if !settings.addresses.iter().any(|c| c.contains(gateway)) {
        return Err(ConfigError::GatewayOffLink(gateway));
    }
    Ok(())
}

fn routes(settings: &Ipv4Settings) -> Result<(), ConfigError> {
    for route in &settings.routes {
        let destination = route.destination;
        if destination.prefix == 0 || destination.prefix > 32 {
            return Err(ConfigError::BadDestination);
        }
        if !destination.is_network() {
            return Err(ConfigError::BadDestination);
        }
        usable(route.next_hop)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
