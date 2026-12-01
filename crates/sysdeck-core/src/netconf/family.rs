//! What differs between IPv4 and IPv6, in one place: the size of an address, the section of
//! the profile, which methods exist, which addresses nobody can have, and how name servers
//! are written in NetworkManager's settings.

use std::{
    fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    str::FromStr,
};

use zbus::{Array, OwnedVariant, Variant};

use super::{model::Method, wire::Section};

pub trait Family: Copy + Eq + fmt::Debug + fmt::Display + FromStr + Into<IpAddr> + 'static {
    /// Bits in an address.
    const BITS: u8;
    /// The section of the profile that holds the settings (`ipv4`, `ipv6`).
    const SECTION: &'static str;
    /// The methods NetworkManager has for this family.
    const METHODS: &'static [Method];

    fn bits(self) -> u128;

    /// Whether the address can be given to a machine, or be a gateway or a name server:
    /// not the unspecified one, loopback, multicast or (IPv4) broadcast.
    fn usable(self) -> bool;

    /// Whether the address is reachable on any link with no network of its own to be in
    /// (the link-local IPv6 ones, which are how a gateway is usually named).
    fn is_link_local(self) -> bool;

    /// The name servers as NetworkManager's `dns` property wants them.
    fn dns_to_variant(servers: &[Self]) -> OwnedVariant;

    /// The name servers of a profile (`dns`, or failing that `dns-data`), cut at `limit`.
    fn dns_from_section(section: &Section, limit: usize) -> Vec<Self>;
}

fn array<'a>(section: &'a Section, name: &str) -> Option<Array<'a>> {
    section.get(name)?.downcast_ref::<Array>().ok()
}

fn dns_data<A: Family>(section: &Section, limit: usize) -> Vec<A> {
    array(section, "dns-data")
        .map(|list| {
            list.iter()
                .take(limit)
                .filter_map(|s| s.downcast_ref::<&str>().ok()?.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

impl Family for Ipv4Addr {
    const BITS: u8 = 32;
    const SECTION: &'static str = "ipv4";
    const METHODS: &'static [Method] = &[
        Method::Auto,
        Method::Manual,
        Method::LinkLocal,
        Method::Disabled,
    ];

    fn bits(self) -> u128 {
        u128::from(u32::from(self))
    }

    fn usable(self) -> bool {
        !(self.is_unspecified() || self.is_loopback() || self.is_multicast() || self.is_broadcast())
    }

    fn is_link_local(self) -> bool {
        false
    }

    /// Numbers in network order, which is how the bytes of the address sit in memory.
    fn dns_to_variant(servers: &[Self]) -> OwnedVariant {
        let numbers: Vec<u32> = servers
            .iter()
            .map(|d| u32::from_ne_bytes(d.octets()))
            .collect();
        owned(numbers)
    }

    fn dns_from_section(section: &Section, limit: usize) -> Vec<Self> {
        let legacy: Vec<Self> = array(section, "dns")
            .map(|list| {
                list.iter()
                    .take(limit)
                    .filter_map(|n| n.downcast_ref::<u32>().ok())
                    .map(|n| Self::from(n.to_ne_bytes()))
                    .collect()
            })
            .unwrap_or_default();
        if legacy.is_empty() {
            dns_data(section, limit)
        } else {
            legacy
        }
    }
}

impl Family for Ipv6Addr {
    const BITS: u8 = 128;
    const SECTION: &'static str = "ipv6";
    const METHODS: &'static [Method] = &[
        Method::Auto,
        Method::Dhcp,
        Method::Manual,
        Method::LinkLocal,
        Method::Ignore,
        Method::Disabled,
    ];

    fn bits(self) -> u128 {
        u128::from(self)
    }

    fn usable(self) -> bool {
        !(self.is_unspecified() || self.is_loopback() || self.is_multicast())
    }

    fn is_link_local(self) -> bool {
        self.segments()[0] & 0xffc0 == 0xfe80
    }

    /// Each server as the 16 bytes of its address.
    fn dns_to_variant(servers: &[Self]) -> OwnedVariant {
        let list: Vec<Vec<u8>> = servers.iter().map(|d| d.octets().to_vec()).collect();
        owned(list)
    }

    fn dns_from_section(section: &Section, limit: usize) -> Vec<Self> {
        let legacy: Vec<Self> = array(section, "dns")
            .map(|list| {
                list.iter()
                    .take(limit)
                    .filter_map(|item| {
                        let bytes: Vec<u8> = item
                            .downcast_ref::<Array>()
                            .ok()?
                            .iter()
                            .filter_map(|b| b.downcast_ref::<u8>().ok())
                            .collect();
                        let octets: [u8; 16] = bytes.try_into().ok()?;
                        Some(Self::from(octets))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if legacy.is_empty() {
            dns_data(section, limit)
        } else {
            legacy
        }
    }
}

#[cfg(test)]
mod tests;
