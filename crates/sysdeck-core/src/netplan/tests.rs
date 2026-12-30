use super::*;
use crate::netconf::{Method, parse_addresses, parse_ip, parse_routes};

fn manual() -> IpConfig {
    let mut config = IpConfig::default();
    config.v4.method = Method::Manual;
    config.v4.addresses = parse_addresses("192.168.1.5/24").unwrap();
    config.v4.gateway = Some(parse_ip("192.168.1.1").unwrap());
    config.v4.routes = parse_routes("10.0.0.0/8 via 192.168.1.9 metric 5").unwrap();
    config
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_owned()).collect()
}

#[test]
fn every_change_crosses_and_comes_back() {
    let changes = [
        Change::SetIp("eth0".into(), Box::new(manual())),
        Change::SetEnabled("eth0".into(), false),
        Change::AddVlan {
            name: "eth0.7".into(),
            link: "eth0".into(),
            id: 7,
        },
        Change::AddBridge {
            name: "br0".into(),
            members: words(&["eth1", "eth2"]),
        },
        Change::AddBond {
            name: "bond0".into(),
            mode: "802.3ad".into(),
            members: words(&["eth3"]),
        },
        Change::Delete("br0".into()),
    ];
    for change in changes {
        let (verb, args) = change.encode();
        assert_eq!(Change::decode(verb, &args), Some(change));
    }
}

#[test]
fn what_sysdeck_would_not_ask_is_refused() {
    for (verb, args) in [
        ("delete", words(&["../x"])),
        ("delete", words(&["a-name-far-too-long"])),
        ("delete", words(&["br0", "extra"])),
        ("add-vlan", words(&["v", "eth0", "4095"])),
        ("add-vlan", words(&["eth0", "eth0", "5"])),
        ("add-bridge", words(&["br0"])),
        ("add-bridge", words(&["br0", "br0"])),
        ("add-bridge", words(&["br0", "eth1", "eth1"])),
        ("add-bond", words(&["bond0", "fast", "eth1"])),
        ("set-enabled", words(&["eth0", "maybe"])),
        ("set-ip", words(&["eth0", "auto"])),
        ("run", words(&["eth0"])),
        ("delete", vec![]),
    ] {
        assert_eq!(Change::decode(verb, &args), None, "{verb} {args:?}");
    }
}

#[test]
fn ip_settings_that_cannot_be_are_refused_on_arrival() {
    let mut bad = manual();
    bad.v4.gateway = Some(parse_ip("10.9.9.9").unwrap());
    assert_eq!(decode_ip(&encode_ip(&bad)), None);
    assert_eq!(decode_ip(&encode_ip(&manual())), Some(manual()));
}

#[test]
fn what_is_told_is_the_whole_change_with_each_setting_of_an_address_named() {
    let said = Change::SetIp("eth0".into(), Box::new(manual())).described();
    for part in [
        "set-ip eth0 v4 method manual",
        "v4 addresses 192.168.1.5/24",
        "v4 gateway 192.168.1.1",
        "v4 dns -",
        "v4 routes 10.0.0.0/8 via 192.168.1.9 metric 5",
        "v4 ignore-auto-dns 0",
        "v4 never-default 0",
        "v6 method",
        "v6 never-default 0",
    ] {
        assert!(said.contains(part), "{part} in {said}");
    }
    let bond = Change::AddBond {
        name: "bond0".into(),
        mode: "active-backup".into(),
        members: words(&["eth1", "eth2"]),
    };
    assert_eq!(bond.described(), "add-bond bond0 active-backup eth1 eth2");
    let vlan = Change::AddVlan {
        name: "eth0.7".into(),
        link: "eth0".into(),
        id: 7,
    };
    assert_eq!(vlan.described(), "add-vlan eth0.7 eth0 7");
    assert_eq!(Change::Delete("br0".into()).described(), "delete br0");
}
