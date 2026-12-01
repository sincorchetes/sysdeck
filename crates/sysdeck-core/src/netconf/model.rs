//! The IPv4 settings of a profile, as the panels edit them.

use std::{fmt, net::Ipv4Addr};

/// Most of each list kept. Everything that comes from NetworkManager or from the user is
/// bounded before it is stored, so a hostile profile cannot make the panel grow.
pub const MAX_ADDRESSES: usize = 8;
pub const MAX_DNS: usize = 8;
pub const MAX_ROUTES: usize = 32;

/// How the interface gets its address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Method {
    /// From the network (DHCP).
    #[default]
    Auto,
    /// The addresses written here.
    Manual,
    /// Only an address of the link-local range, with no server.
    LinkLocal,
    /// No IPv4 at all.
    Disabled,
}

impl Method {
    /// The name NetworkManager gives it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::LinkLocal => "link-local",
            Self::Disabled => "disabled",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Auto, Self::Manual, Self::LinkLocal, Self::Disabled]
            .into_iter()
            .find(|method| method.name() == name)
    }
}

/// An address with the length of its network (`192.168.1.5/24`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cidr {
    pub address: Ipv4Addr,
    pub prefix: u8,
}

impl Cidr {
    /// The mask the prefix stands for.
    pub fn mask(self) -> u32 {
        u32::MAX
            .checked_shl(32 - u32::from(self.prefix.min(32)))
            .unwrap_or(0)
    }

    /// Whether `other` is in the same network.
    pub fn contains(self, other: Ipv4Addr) -> bool {
        u32::from(self.address) & self.mask() == u32::from(other) & self.mask()
    }

    /// Whether the address is the start of its network, with no host bits set.
    pub fn is_network(self) -> bool {
        u32::from(self.address) & !self.mask() == 0
    }
}

impl fmt::Display for Cidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.address, self.prefix)
    }
}

/// A route that is not the default one: where it leads and through whom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    pub destination: Cidr,
    pub next_hop: Ipv4Addr,
    pub metric: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ipv4Settings {
    pub method: Method,
    /// Only with [`Method::Manual`].
    pub addresses: Vec<Cidr>,
    /// Only with [`Method::Manual`], and inside one of the addresses' networks.
    pub gateway: Option<Ipv4Addr>,
    /// Name servers, tried in order.
    pub dns: Vec<Ipv4Addr>,
    /// Keep the name servers the network gives away, so only `dns` is used.
    pub ignore_auto_dns: bool,
    pub routes: Vec<Route>,
    /// Never use this connection as the default route.
    pub never_default: bool,
}

#[cfg(test)]
mod tests;
