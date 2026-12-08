//! What firewalld's zones hold, and the checks on what goes to it and comes from it.

use std::fmt;

pub const MAX_ZONES: usize = 64;
pub const MAX_ENTRIES: usize = 256;
pub const MAX_SERVICES: usize = 1024;
const MAX_NAME: usize = 64;

/// A zone or service name firewalld could have: only these are shown or sent back.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// At most `max` plain names, sorted.
pub fn plain_names(names: impl IntoIterator<Item = String>, max: usize) -> Vec<String> {
    let mut out: Vec<_> = names
        .into_iter()
        .filter(|n| plain_name(n))
        .take(max)
        .collect();
    out.sort();
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub name: String,
    pub interfaces: Vec<String>,
    pub sources: Vec<String>,
}

/// The zones of the machine and the services firewalld knows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zones {
    pub default: String,
    pub zones: Vec<Zone>,
    pub known_services: Vec<String>,
}

const PROTOCOLS: [&str; 4] = ["tcp", "udp", "sctp", "dccp"];

/// A port or a range of ports of one protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    first: u16,
    last: u16,
    protocol: &'static str,
}

impl Port {
    /// Reads `8080/tcp` or `6000-6010/udp`.
    pub fn parse(text: &str) -> Option<Self> {
        let (ports, protocol) = text.trim().split_once('/')?;
        let protocol = PROTOCOLS.into_iter().find(|p| *p == protocol)?;
        let (first, last) = ports.split_once('-').unwrap_or((ports, ports));
        let (first, last) = (number(first)?, number(last)?);
        (first <= last).then_some(Self {
            first,
            last,
            protocol,
        })
    }

    /// The ports as firewalld writes them, without the protocol.
    pub fn range(&self) -> String {
        if self.first == self.last {
            self.first.to_string()
        } else {
            format!("{}-{}", self.first, self.last)
        }
    }

    pub fn protocol(&self) -> &'static str {
        self.protocol
    }

    pub fn includes_ssh(&self) -> bool {
        self.protocol == "tcp" && (self.first..=self.last).contains(&22)
    }
}

fn number(text: &str) -> Option<u16> {
    let plain = text.chars().all(|c| c.is_ascii_digit());
    text.parse().ok().filter(|n| plain && *n > 0)
}

impl fmt::Display for Port {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.range(), self.protocol)
    }
}

/// One thing a zone lets in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Service(String),
    Port(Port),
}

impl Entry {
    /// Whether taking it away may cut off a remote session.
    pub fn is_ssh(&self) -> bool {
        match self {
            Entry::Service(name) => name == "ssh",
            Entry::Port(port) => port.includes_ssh(),
        }
    }
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Entry::Service(name) => f.write_str(name),
            Entry::Port(port) => port.fmt(f),
        }
    }
}

/// A change the user confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Add { zone: String, entry: Entry },
    Remove { zone: String, entry: Entry },
    SetDefault { zone: String },
}

#[cfg(test)]
mod tests;
