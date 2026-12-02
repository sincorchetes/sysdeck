//! Reading a WireGuard configuration (`wg-quick`'s `.conf`) into a NetworkManager profile.

use std::collections::HashMap;

use zbus::{OwnedVariant, Variant};

mod lines;
mod values;

use lines::{Peer, read};
#[cfg(test)]
pub(super) use values::is_key;
pub(super) use values::{is_host, number};

use super::{ImportError, Imported, interface_name, name_from};
use crate::netconf::{self, Cidr, IpConfig, IpSettings, Method, Settings};

type Dict = HashMap<String, OwnedVariant>;

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

fn peer_dict(peer: &Peer) -> Result<Dict, ImportError> {
    let public = peer
        .public_key
        .clone()
        .ok_or(ImportError::Missing("PublicKey"))?;
    let mut dict = Dict::from([
        ("public-key".to_owned(), owned(public)),
        ("allowed-ips".to_owned(), owned(peer.allowed.clone())),
    ]);
    if let Some(endpoint) = &peer.endpoint {
        dict.insert("endpoint".into(), owned(endpoint.clone()));
    }
    if let Some(keepalive) = peer.keepalive {
        dict.insert("persistent-keepalive".into(), owned(keepalive));
    }
    if let Some(key) = &peer.preshared_key {
        dict.insert("preshared-key".into(), owned(key.clone()));
        dict.insert("preshared-key-flags".into(), owned(0_u32));
    }
    Ok(dict)
}

/// Manual with these addresses, or the family left alone when there are none.
fn family<A: netconf::Family>(addresses: Vec<Cidr<A>>, dns: Vec<A>) -> IpSettings<A> {
    if addresses.is_empty() {
        return IpSettings {
            method: Method::Disabled,
            ..IpSettings::default()
        };
    }
    IpSettings {
        method: Method::Manual,
        addresses,
        dns,
        ..IpSettings::default()
    }
}

pub fn parse(stem: &str, text: &str) -> Result<Imported, ImportError> {
    let reading = read(text)?;
    let interface = reading
        .interface
        .ok_or(ImportError::Missing("[Interface]"))?;
    let private = interface
        .private_key
        .clone()
        .ok_or(ImportError::Missing("PrivateKey"))?;
    if interface.v4.is_empty() && interface.v6.is_empty() {
        return Err(ImportError::Missing("Address"));
    }
    if reading.peers.is_empty() {
        return Err(ImportError::Missing("[Peer]"));
    }
    let peers = reading
        .peers
        .iter()
        .map(peer_dict)
        .collect::<Result<Vec<_>, _>>()?;
    let name = name_from(stem);
    let mut wireguard = Dict::from([
        ("private-key".to_owned(), owned(private)),
        ("private-key-flags".to_owned(), owned(0_u32)),
        ("peers".to_owned(), owned(peers)),
    ]);
    for (key, value) in [
        ("listen-port", interface.listen_port),
        ("mtu", interface.mtu),
    ] {
        if let Some(value) = value {
            wireguard.insert(key.to_owned(), owned(value));
        }
    }
    let connection = Dict::from([
        ("id".to_owned(), owned(name.clone())),
        ("type".to_owned(), owned("wireguard".to_owned())),
        ("interface-name".to_owned(), owned(interface_name(&name))),
        ("autoconnect".to_owned(), owned(false)),
    ]);
    let settings = Settings::from([
        ("connection".to_owned(), connection),
        ("wireguard".to_owned(), wireguard),
    ]);
    let ip = IpConfig {
        v4: family(interface.v4, interface.dns4),
        v6: family(interface.v6, interface.dns6),
    };
    let settings = netconf::write_config(settings, &ip).map_err(|_| ImportError::Invalid)?;
    Ok(Imported {
        name,
        settings,
        ignored: reading.ignored,
    })
}
