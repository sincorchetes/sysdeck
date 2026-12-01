use super::*;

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
    let written = write_ipv4(profile(), &full()).unwrap();
    assert_eq!(read_ipv4(&written), full());
}

#[test]
fn automatic_settings_round_trip_and_write_no_addresses() {
    let written = write_ipv4(profile(), &Ipv4Settings::default()).unwrap();
    assert_eq!(read_ipv4(&written), Ipv4Settings::default());
    let section = &written["ipv4"];
    assert!(!section.contains_key("address-data") && !section.contains_key("gateway"));
}

#[test]
fn other_sections_and_other_ipv4_keys_are_kept() {
    let written = write_ipv4(profile(), &full()).unwrap();
    assert_eq!(text(&written["connection"], "type"), Some("802-3-ethernet"));
    assert_eq!(text(&written["ipv4"], "dhcp-hostname"), Some("box"));
}

#[test]
fn what_was_set_before_and_is_no_longer_wanted_does_not_stay() {
    let first = write_ipv4(profile(), &full()).unwrap();
    let second = write_ipv4(first, &Ipv4Settings::default()).unwrap();
    let section = &second["ipv4"];
    for key in ["address-data", "gateway", "dns", "route-data"] {
        assert!(!section.contains_key(key), "{key}");
    }
    assert_eq!(read_ipv4(&second), Ipv4Settings::default());
}

#[test]
fn name_servers_are_written_as_numbers_in_network_order() {
    let written = write_ipv4(profile(), &full()).unwrap();
    let first = array(&written["ipv4"], "dns")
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
        write_ipv4(profile(), &bad),
        Err(EditError::Invalid(ConfigError::NoAddress))
    );
}

#[test]
fn a_profile_that_logs_in_is_not_touched() {
    let mut login = profile();
    login.insert("802-1x".into(), Section::new());
    assert_eq!(write_ipv4(login, &full()), Err(EditError::NeedsLogin));
}

#[test]
fn a_profile_without_an_ipv4_section_reads_as_automatic() {
    assert_eq!(read_ipv4(&Settings::new()), Ipv4Settings::default());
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
    let read = read_ipv4(&settings);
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
    assert_eq!(read_ipv4(&settings).dns, vec![ip("8.8.8.8")]);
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
    assert_eq!(read_ipv4(&settings).addresses.len(), MAX_ADDRESSES);
}
