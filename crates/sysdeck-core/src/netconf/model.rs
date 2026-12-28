//! The IP settings of a profile, as the panels edit them, for IPv4 and for IPv6.

use std::{
    fmt,
    net::{Ipv4Addr, Ipv6Addr},
};

use super::family::Family;

/// Most of each list kept. Everything that comes from NetworkManager or from the user is
/// bounded before it is stored, so a hostile profile cannot make the panel grow.
pub const MAX_ADDRESSES: usize = 8;
pub const MAX_DNS: usize = 8;
pub const MAX_ROUTES: usize = 32;

/// How the interface gets its address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Method {
    /// From the network: DHCP for IPv4, router advertisements (and DHCPv6 if asked) for
    /// IPv6.
    #[default]
    Auto,
    /// DHCPv6 only. IPv6 only.
    Dhcp,
    /// The addresses written here.
    Manual,
    /// Only an address of the link-local range, with no server.
    LinkLocal,
    /// Leave IPv6 to others: no address is set, but it is not turned off. IPv6 only.
    Ignore,
    /// None at all.
    Disabled,
}

const METHODS: [(Method, &str); 6] = [
    (Method::Auto, "auto"),
    (Method::Dhcp, "dhcp"),
    (Method::Manual, "manual"),
    (Method::LinkLocal, "link-local"),
    (Method::Ignore, "ignore"),
    (Method::Disabled, "disabled"),
];

impl Method {
    /// The name NetworkManager gives it.
    pub fn name(self) -> &'static str {
        METHODS
            .iter()
            .find(|(method, _)| *method == self)
            .map_or("auto", |(_, name)| name)
    }

    pub fn from_name(name: &str) -> Option<Self> {
        METHODS
            .iter()
            .find(|(_, known)| *known == name)
            .map(|(method, _)| *method)
    }
}

/// An address with the length of its network (`192.168.1.5/24`, `fd00::5/64`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cidr<A: Family = Ipv4Addr> {
    pub address: A,
    pub prefix: u8,
}

impl<A: Family> Cidr<A> {
    /// The mask the prefix stands for, in the low bits of a number.
    pub fn mask(self) -> u128 {
        let bits = u32::from(A::BITS);
        let prefix = u32::from(self.prefix).min(bits);
        let all = 1u128
            .checked_shl(bits)
            .map_or(u128::MAX, |one| one.saturating_sub(1));
        let host = 1u128
            .checked_shl(bits.saturating_sub(prefix))
            .map_or(u128::MAX, |one| one.saturating_sub(1));
        all & !host
    }

    /// Whether `other` is in the same network.
    pub fn contains(self, other: A) -> bool {
        self.address.bits() & self.mask() == other.bits() & self.mask()
    }

    /// Whether the address is the start of its network, with no host bits set.
    pub fn is_network(self) -> bool {
        self.address.bits() & !self.mask() & Self::all_bits() == 0
    }

    fn all_bits() -> u128 {
        1u128
            .checked_shl(u32::from(A::BITS))
            .map_or(u128::MAX, |one| one.saturating_sub(1))
    }
}

impl<A: Family> fmt::Display for Cidr<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.address, self.prefix)
    }
}

/// A route that is not the default one: where it leads and through whom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route<A: Family = Ipv4Addr> {
    pub destination: Cidr<A>,
    pub next_hop: A,
    pub metric: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IpSettings<A: Family = Ipv4Addr> {
    pub method: Method,
    /// Only with [`Method::Manual`].
    pub addresses: Vec<Cidr<A>>,
    /// Only with [`Method::Manual`], and inside one of the addresses' networks (or, in
    /// IPv6, a link-local address).
    pub gateway: Option<A>,
    /// Name servers, tried in order.
    pub dns: Vec<A>,
    /// Keep the name servers the network gives away, so only `dns` is used.
    pub ignore_auto_dns: bool,
    pub routes: Vec<Route<A>>,
    /// Never use this connection as the default route.
    pub never_default: bool,
}

impl<A: Family> Default for IpSettings<A> {
    fn default() -> Self {
        Self {
            method: Method::Auto,
            addresses: vec![],
            gateway: None,
            dns: vec![],
            ignore_auto_dns: false,
            routes: vec![],
            never_default: false,
        }
    }
}

pub type Ipv4Settings = IpSettings<Ipv4Addr>;
pub type Ipv6Settings = IpSettings<Ipv6Addr>;

/// Both families of a profile, which are saved together.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IpConfig {
    pub v4: Ipv4Settings,
    pub v6: Ipv6Settings,
}

#[cfg(test)]
mod tests;
