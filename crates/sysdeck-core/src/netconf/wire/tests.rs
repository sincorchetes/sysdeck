use std::net::Ipv4Addr;

use super::*;
use crate::netconf::model::Ipv4Settings;

fn ip(text: &str) -> Ipv4Addr {
    text.parse().unwrap()
}

fn cidr(text: &str, prefix: u8) -> Cidr {
    Cidr {
        address: ip(text),
        prefix,
    }
}

fn full() -> Ipv4Settings {
    Ipv4Settings {
        method: Method::Manual,
        addresses: vec![cidr("192.168.1.5", 24), cidr("10.0.0.2", 8)],
        gateway: Some(ip("192.168.1.1")),
        dns: vec![ip("1.1.1.1"), ip("9.9.9.9")],
        ignore_auto_dns: true,
        routes: vec![
            Route {
                destination: cidr("172.16.0.0", 12),
                next_hop: ip("192.168.1.254"),
                metric: Some(100),
            },
            Route {
                destination: cidr("10.9.0.0", 16),
                next_hop: ip("10.0.0.1"),
                metric: None,
            },
        ],
        never_default: true,
    }
}

fn profile() -> Settings {
    Settings::from([
        (
            "connection".to_owned(),
            entry(vec![("type", owned("802-3-ethernet".to_owned()))]),
        ),
        (
            "ipv4".to_owned(),
            entry(vec![("dhcp-hostname", owned("box".to_owned()))]),
        ),
    ])
}

#[test]
fn what_is_written_reads_back_the_same() {
    let written = write_ip(profile(), &full()).unwrap();
    assert_eq!(read_ip::<Ipv4Addr>(&written), full());
}

#[test]
fn automatic_settings_round_trip_and_write_no_addresses() {
    let written = write_ip(profile(), &Ipv4Settings::default()).unwrap();
    assert_eq!(read_ip::<Ipv4Addr>(&written), Ipv4Settings::default());
    let section = &written["ipv4"];
    assert!(!section.contains_key("address-data") && !section.contains_key("gateway"));
}

#[test]
fn other_sections_and_other_ipv4_keys_are_kept() {
    let written = write_ip(profile(), &full()).unwrap();
    assert_eq!(text(&written["connection"], "type"), Some("802-3-ethernet"));
    assert_eq!(text(&written["ipv4"], "dhcp-hostname"), Some("box"));
}

#[test]
fn what_was_set_before_and_is_no_longer_wanted_does_not_stay() {
    let first = write_ip(profile(), &full()).unwrap();
    let second = write_ip(first, &Ipv4Settings::default()).unwrap();
    let section = &second["ipv4"];
    for key in ["address-data", "gateway", "dns", "route-data"] {
        assert!(!section.contains_key(key), "{key}");
    }
    assert_eq!(read_ip::<Ipv4Addr>(&second), Ipv4Settings::default());
}

#[test]
fn name_servers_are_written_as_numbers_in_network_order() {
    let written = write_ip(profile(), &full()).unwrap();
    let first = written["ipv4"]["dns"]
        .downcast_ref::<zbus::Array>()
        .unwrap()
        .iter()
        .next()
        .and_then(|n| n.downcast_ref::<u32>().ok())
        .unwrap();
    assert_eq!(first.to_ne_bytes(), [1, 1, 1, 1]);
}

#[test]
fn settings_that_are_not_valid_are_refused_and_nothing_is_built() {
    let bad = Ipv4Settings {
        method: Method::Manual,
        ..Ipv4Settings::default()
    };
    assert_eq!(
        write_ip(profile(), &bad),
        Err(EditError::Invalid(ConfigError::NoAddress))
    );
}

#[test]
fn a_profile_that_logs_in_keeps_its_login_when_its_addresses_are_written() {
    let mut login = profile();
    login.insert("802-1x".into(), Section::new());
    let written = write_ip(login, &full()).unwrap();
    assert!(written.contains_key("802-1x") && written.contains_key("ipv4"));
}

#[test]
fn a_profile_without_an_ipv4_section_reads_as_automatic() {
    assert_eq!(
        read_ip::<Ipv4Addr>(&Settings::new()),
        Ipv4Settings::default()
    );
}

#[test]
fn entries_of_the_wrong_type_or_with_bad_values_are_left_out() {
    let section = entry(vec![
        ("method", owned(7_u32)),
        ("gateway", owned("not an address".to_owned())),
        (
            "address-data",
            owned(vec![
                entry(vec![
                    ("address", owned("10.0.0.2".to_owned())),
                    ("prefix", owned(33_u32)),
                ]),
                entry(vec![
                    ("address", owned("nope".to_owned())),
                    ("prefix", owned(8_u32)),
                ]),
                entry(vec![("address", owned("10.0.0.3".to_owned()))]),
                entry(vec![
                    ("address", owned("10.0.0.4".to_owned())),
                    ("prefix", owned(8_u32)),
                ]),
            ]),
        ),
        ("dns", owned("not a list".to_owned())),
        ("never-default", owned("yes".to_owned())),
    ]);
    let settings = Settings::from([("ipv4".to_owned(), section)]);
    let read = read_ip::<Ipv4Addr>(&settings);
    assert_eq!(read.method, Method::Auto);
    assert_eq!(read.gateway, None);
    assert_eq!(read.addresses, vec![cidr("10.0.0.4", 8)]);
    assert!(read.dns.is_empty() && !read.never_default);
}

#[test]
fn the_newer_list_of_name_servers_is_used_when_the_old_one_is_missing() {
    let section = entry(vec![(
        "dns-data",
        owned(vec!["8.8.8.8".to_owned(), "nope".to_owned()]),
    )]);
    let settings = Settings::from([("ipv4".to_owned(), section)]);
    assert_eq!(read_ip::<Ipv4Addr>(&settings).dns, vec![ip("8.8.8.8")]);
}

#[test]
fn what_a_profile_lists_is_bounded_when_read() {
    let many: Vec<Section> = (0..100)
        .map(|i| {
            entry(vec![
                ("address", owned(format!("10.0.0.{i}"))),
                ("prefix", owned(24_u32)),
            ])
        })
        .collect();
    let settings = Settings::from([(
        "ipv4".to_owned(),
        entry(vec![("address-data", owned(many))]),
    )]);
    assert_eq!(
        read_ip::<Ipv4Addr>(&settings).addresses.len(),
        MAX_ADDRESSES
    );
}

fn full6() -> crate::netconf::model::Ipv6Settings {
    let ip6 = |t: &str| t.parse::<std::net::Ipv6Addr>().unwrap();
    crate::netconf::model::Ipv6Settings {
        method: Method::Manual,
        addresses: vec![Cidr {
            address: ip6("fd00:1::5"),
            prefix: 64,
        }],
        gateway: Some(ip6("fd00:1::1")),
        dns: vec![ip6("2606:4700:4700::1111"), ip6("fd00::53")],
        ignore_auto_dns: true,
        routes: vec![Route {
            destination: Cidr {
                address: ip6("fd00:9::"),
                prefix: 48,
            },
            next_hop: ip6("fd00:1::2"),
            metric: Some(7),
        }],
        never_default: true,
    }
}

#[test]
fn ipv6_settings_read_back_what_was_written() {
    let written = write_ip(profile(), &full6()).unwrap();
    assert_eq!(read_ip::<std::net::Ipv6Addr>(&written), full6());
    assert!(written.contains_key("ipv6"));
}

#[test]
fn both_families_are_written_and_read_together_without_touching_each_other() {
    let config = IpConfig {
        v4: full(),
        v6: full6(),
    };
    let written = write_config(profile(), &config).unwrap();
    assert_eq!(read_config(&written), config);
    assert_eq!(text(&written["ipv4"], "dhcp-hostname"), Some("box"));
}

#[test]
fn nothing_is_written_if_either_family_is_not_valid() {
    let bad6 = crate::netconf::model::Ipv6Settings {
        method: Method::Manual,
        ..Default::default()
    };
    let config = IpConfig {
        v4: full(),
        v6: bad6,
    };
    assert_eq!(
        write_config(profile(), &config),
        Err(EditError::Invalid(ConfigError::NoAddress))
    );
}

#[test]
fn a_profile_that_logs_in_keeps_its_login_in_either_family() {
    let mut login = profile();
    login.insert("802-1x".into(), Section::new());
    let written = write_config(login, &IpConfig::default()).unwrap();
    assert!(written.contains_key("802-1x"));
}

#[test]
fn an_ipv4_only_profile_reads_as_automatic_ipv6() {
    let written = write_ip(profile(), &full()).unwrap();
    assert_eq!(
        read_config(&written).v6,
        crate::netconf::model::Ipv6Settings::default()
    );
}
