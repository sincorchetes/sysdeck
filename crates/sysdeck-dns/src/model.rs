//! What the panel shows, in its own terms. Everything that comes from the bus is untrusted and
//! is cleaned and bounded on the way in.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The longest text taken from the bus (a domain is at most 253).
pub const MAX_TEXT: usize = 255;
/// Most servers, domains and answers taken.
pub const MAX_SERVERS: usize = 64;
pub const MAX_DOMAINS: usize = 128;
pub const MAX_ANSWERS: usize = 64;

/// A text from the bus: control characters replaced, and bounded.
pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// An address from the bus: four or sixteen bytes, and nothing else.
pub fn address(bytes: &[u8]) -> Option<IpAddr> {
    match bytes.len() {
        4 => Some(IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?))),
        16 => Some(IpAddr::V6(Ipv6Addr::from(
            <[u8; 16]>::try_from(bytes).ok()?,
        ))),
        _ => None,
    }
}

/// The interface a setting belongs to: none (the whole machine) or one by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Link {
    Global,
    Index(u32),
}

impl Link {
    pub fn of(index: i32) -> Self {
        u32::try_from(index)
            .ok()
            .filter(|i| *i != 0)
            .map_or(Self::Global, Self::Index)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub link: Link,
    pub address: IpAddr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Domain {
    pub link: Link,
    pub name: String,
    /// It is only used to decide where a name is asked, not added to short names.
    pub route_only: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cache {
    pub size: u64,
    pub hits: u64,
    pub misses: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Dnssec {
    pub secure: u64,
    pub insecure: u64,
    pub bogus: u64,
    pub indeterminate: u64,
}

/// `systemd-resolved`, as it is now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// How `/etc/resolv.conf` is managed: `stub`, `uplink`, `static`, `foreign`, `missing`.
    pub mode: String,
    /// Whether the stub at 127.0.0.53 listens: `yes`, `no`, `udp`, `tcp`.
    pub stub: String,
    pub dnssec: String,
    pub over_tls: String,
    pub llmnr: String,
    pub mdns: String,
    pub current: Option<Server>,
    pub servers: Vec<Server>,
    pub fallback: Vec<IpAddr>,
    pub domains: Vec<Domain>,
    pub cache: Cache,
    /// Questions being asked now, and asked in all.
    pub transactions: (u64, u64),
    pub dnssec_verdicts: Dnssec,
    /// The names of the interfaces, by number, for the ones that are known.
    pub names: Vec<(u32, String)>,
}

impl Snapshot {
    /// The name of an interface, or what to call it when it has none.
    pub fn link_name(&self, link: Link) -> String {
        match link {
            Link::Global => "global".to_owned(),
            Link::Index(i) => self
                .names
                .iter()
                .find(|(n, _)| *n == i)
                .map_or_else(|| format!("link {i}"), |(_, name)| name.clone()),
        }
    }
}

/// What a lookup asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Query {
    Name(String),
    Address(IpAddr),
}

/// What the machine answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub query: Query,
    /// Addresses, for a name; names, for an address.
    pub results: Vec<String>,
    /// The name the answer is about, when it is not the one asked (a CNAME).
    pub canonical: Option<String>,
    pub from: Source,
}

/// Where an answer came from, as `systemd-resolved` says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Source {
    pub cache: bool,
    pub network: bool,
    pub local: bool,
    /// Signed and checked (DNSSEC).
    pub authenticated: bool,
    /// Asked over an encrypted link.
    pub encrypted: bool,
    pub protocol: Protocol,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Protocol {
    #[default]
    Dns,
    Llmnr,
    Mdns,
}

impl Source {
    /// Reads the flags `ResolveHostname` and `ResolveAddress` give back, as `org.freedesktop.resolve1(5)`
    /// defines them: the protocol in bits 0 to 4, `AUTHENTICATED` 9, `CONFIDENTIAL` 18, `SYNTHETIC` 19,
    /// `FROM_CACHE` 20, `FROM_ZONE` 21, `FROM_TRUST_ANCHOR` 22, `FROM_NETWORK` 23 and `FROM_HOOK` 27.
    pub fn of(flags: u64) -> Self {
        let has = |bit: u32| flags & (1_u64 << bit) != 0;
        let protocol = if has(1) || has(2) {
            Protocol::Llmnr
        } else if has(3) || has(4) {
            Protocol::Mdns
        } else {
            Protocol::Dns
        };
        Self {
            cache: has(20),
            network: has(23),
            local: has(19) || has(21) || has(22) || has(27),
            authenticated: has(9),
            encrypted: has(18),
            protocol,
        }
    }
}

#[cfg(test)]
mod tests;
