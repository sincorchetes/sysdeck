//! The IP configurations of the fake NetworkManager: what the interface got from the
//! network, for IPv4 and IPv6.

use zbus::interface;

use super::{Dicts, dict, owned};

pub struct Ip4Config;

#[interface(name = "org.freedesktop.NetworkManager.IP4Config")]
impl Ip4Config {
    #[zbus(property)]
    fn address_data(&self) -> Dicts {
        vec![dict(vec![
            ("address", owned("192.168.1.5")),
            ("prefix", owned(24_u32)),
        ])]
    }

    #[zbus(property)]
    fn gateway(&self) -> String {
        "192.168.1.1".into()
    }

    #[zbus(property)]
    fn nameserver_data(&self) -> Dicts {
        vec![dict(vec![("address", owned("1.1.1.1"))])]
    }
}

/// The IPv6 side: the machine's own addresses (one of them link-local), a gateway and the
/// name servers as lists of bytes, which is how NetworkManager gives them.
pub struct Ip6Config;

#[interface(name = "org.freedesktop.NetworkManager.IP6Config")]
impl Ip6Config {
    #[zbus(property)]
    fn address_data(&self) -> Dicts {
        vec![
            dict(vec![
                ("address", owned("fd00:1::5")),
                ("prefix", owned(64_u32)),
            ]),
            dict(vec![
                ("address", owned("fe80::1")),
                ("prefix", owned(64_u32)),
            ]),
        ]
    }

    #[zbus(property)]
    fn gateway(&self) -> String {
        "fe80::ffff".into()
    }

    #[zbus(property)]
    fn nameservers(&self) -> Vec<Vec<u8>> {
        let server: std::net::Ipv6Addr = "fd00::53".parse().expect("an address");
        vec![server.octets().to_vec()]
    }
}
