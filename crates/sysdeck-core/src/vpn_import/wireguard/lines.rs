//! Reading the lines of a WireGuard file: its sections, and what each setting says.

use std::net::{Ipv4Addr, Ipv6Addr};

use super::{
    ImportError,
    values::{is_endpoint, is_key, items, number},
};
use crate::netconf::{Cidr, parse_cidr};
use crate::vpn_import::{MAX_FILE, MAX_LINES};

const MAX_PEERS: usize = 16;
const MAX_ALLOWED: usize = 64;
const MAX_ADDRESSES: usize = 16;
const MAX_DNS: usize = 8;
const MAX_IGNORED: usize = 16;
/// Settings of a configuration that run commands: the file is refused for having them.
const COMMANDS: [(&str, &str); 4] = [
    ("preup", "PreUp"),
    ("postup", "PostUp"),
    ("predown", "PreDown"),
    ("postdown", "PostDown"),
];

#[derive(Default)]
pub(super) struct Interface {
    pub(super) private_key: Option<String>,
    pub(super) v4: Vec<Cidr<Ipv4Addr>>,
    pub(super) v6: Vec<Cidr<Ipv6Addr>>,
    pub(super) dns4: Vec<Ipv4Addr>,
    pub(super) dns6: Vec<Ipv6Addr>,
    pub(super) listen_port: Option<u32>,
    pub(super) mtu: Option<u32>,
}

#[derive(Default)]
pub(super) struct Peer {
    pub(super) public_key: Option<String>,
    pub(super) preshared_key: Option<String>,
    pub(super) allowed: Vec<String>,
    pub(super) endpoint: Option<String>,
    pub(super) keepalive: Option<u32>,
}

enum Section {
    Interface,
    Peer,
}

/// What is read so far.
#[derive(Default)]
pub(super) struct Reading {
    pub(super) interface: Option<Interface>,
    pub(super) peers: Vec<Peer>,
    pub(super) ignored: Vec<String>,
}

/// An address of a machine, with its prefix or, without one, the whole address.
fn address(item: &str, interface: &mut Interface) -> bool {
    let with_prefix = |item: &str, whole: u8| {
        if item.contains('/') {
            item.to_owned()
        } else {
            format!("{item}/{whole}")
        }
    };
    if let Ok(cidr) = parse_cidr::<Ipv4Addr>(&with_prefix(item, 32)) {
        interface.v4.push(cidr);
    } else if let Ok(cidr) = parse_cidr::<Ipv6Addr>(&with_prefix(item, 128)) {
        interface.v6.push(cidr);
    } else {
        return false;
    }
    interface.v4.len().saturating_add(interface.v6.len()) <= MAX_ADDRESSES
}

fn ignore(reading: &mut Reading, key: &str) {
    let key: String = key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(32)
        .collect();
    if reading.ignored.len() < MAX_IGNORED && !key.is_empty() && !reading.ignored.contains(&key) {
        reading.ignored.push(key);
    }
}

fn interface_key(
    reading: &mut Reading,
    key: &str,
    value: &str,
    line: usize,
) -> Result<(), ImportError> {
    if let Some((_, name)) = COMMANDS.iter().find(|(lower, _)| *lower == key) {
        return Err(ImportError::Forbidden(name));
    }
    let Some(interface) = reading.interface.as_mut() else {
        return Ok(());
    };
    match key {
        "privatekey" if is_key(value) => interface.private_key = Some(value.to_owned()),
        "privatekey" => return Err(ImportError::Bad(line, "key")),
        "address" => {
            if !items(value).all(|item| address(item, interface)) {
                return Err(ImportError::Bad(line, "address"));
            }
        }
        "dns" => {
            let mut domains = false;
            for item in items(value) {
                match (item.parse::<Ipv4Addr>(), item.parse::<Ipv6Addr>()) {
                    (Ok(v4), _) => interface.dns4.push(v4),
                    (_, Ok(v6)) => interface.dns6.push(v6),
                    _ => domains = true,
                }
            }
            if interface.dns4.len().saturating_add(interface.dns6.len()) > MAX_DNS {
                return Err(ImportError::TooMany("DNS servers"));
            }
            if domains {
                ignore(reading, "DNSdomains");
            }
        }
        "listenport" => {
            interface.listen_port =
                Some(number(value, 1..=65535).ok_or(ImportError::Bad(line, "port"))?);
        }
        "mtu" => {
            interface.mtu = Some(number(value, 576..=9000).ok_or(ImportError::Bad(line, "number"))?)
        }
        _ => ignore(reading, key),
    }
    Ok(())
}

fn peer_key(reading: &mut Reading, key: &str, value: &str, line: usize) -> Result<(), ImportError> {
    let Some(peer) = reading.peers.last_mut() else {
        return Ok(());
    };
    match key {
        "publickey" if is_key(value) => peer.public_key = Some(value.to_owned()),
        "presharedkey" if is_key(value) => peer.preshared_key = Some(value.to_owned()),
        "publickey" | "presharedkey" => return Err(ImportError::Bad(line, "key")),
        "allowedips" => {
            for item in items(value) {
                let cidr = parse_cidr::<Ipv4Addr>(item)
                    .map(|c| c.to_string())
                    .or_else(|_| parse_cidr::<Ipv6Addr>(item).map(|c| c.to_string()))
                    .map_err(|_| ImportError::Bad(line, "address"))?;
                peer.allowed.push(cidr);
            }
            if peer.allowed.len() > MAX_ALLOWED {
                return Err(ImportError::TooMany("allowed addresses"));
            }
        }
        "endpoint" if is_endpoint(value) => peer.endpoint = Some(value.to_owned()),
        "endpoint" => return Err(ImportError::Bad(line, "endpoint")),
        "persistentkeepalive" if value.eq_ignore_ascii_case("off") => peer.keepalive = Some(0),
        "persistentkeepalive" => {
            peer.keepalive =
                Some(number(value, 0..=65535).ok_or(ImportError::Bad(line, "number"))?);
        }
        _ => ignore(reading, key),
    }
    Ok(())
}

/// The name of a section if the line is a header (`[Peer]`), in lower case.
fn header(line: &str) -> Option<String> {
    line.strip_prefix('[')?
        .strip_suffix(']')
        .map(|name| name.trim().to_ascii_lowercase())
}

pub(super) fn read(text: &str) -> Result<Reading, ImportError> {
    if text.len() > MAX_FILE || text.lines().count() > MAX_LINES {
        return Err(ImportError::TooLarge);
    }
    let mut reading = Reading::default();
    let mut section = None;
    for (at, raw) in text.lines().enumerate() {
        let line = at.saturating_add(1);
        let content = raw.split('#').next().unwrap_or("").trim();
        if content.is_empty() {
            continue;
        }
        if let Some(name) = header(content) {
            section = Some(match name.as_str() {
                "interface" if reading.interface.is_none() => {
                    reading.interface = Some(Interface::default());
                    Section::Interface
                }
                "peer" if reading.peers.len() < MAX_PEERS => {
                    reading.peers.push(Peer::default());
                    Section::Peer
                }
                "peer" => return Err(ImportError::TooMany("peers")),
                _ => return Err(ImportError::Bad(line, "section")),
            });
            continue;
        }
        let (key, value) = content
            .split_once('=')
            .ok_or(ImportError::Bad(line, "line"))?;
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        match section {
            Some(Section::Interface) => interface_key(&mut reading, &key, value, line)?,
            Some(Section::Peer) => peer_key(&mut reading, &key, value, line)?,
            None => return Err(ImportError::Bad(line, "before a section")),
        }
    }
    Ok(reading)
}
