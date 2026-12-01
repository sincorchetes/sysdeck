use zbus::Variant;

use super::*;
use crate::model::tests::link as blank;

fn value<'a, T>(v: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(v).try_to_owned().unwrap()
}

fn props(list: Vec<(&str, OwnedVariant)>) -> Properties {
    list.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn device(kind: u32, state: u32) -> Properties {
    props(vec![
        ("DeviceType", value(kind)),
        ("State", value(state)),
        ("Interface", value("eth0")),
    ])
}

fn wired(carrier: bool, speed: u32) -> Properties {
    props(vec![
        ("Carrier", value(carrier)),
        ("Speed", value(speed)),
        ("HwAddress", value("AA:BB:CC:DD:EE:FF")),
    ])
}

fn entry(address: &str, prefix: u32) -> Properties {
    props(vec![("address", value(address)), ("prefix", value(prefix))])
}

fn config(addresses: Vec<Properties>, gateway: &str, dns: Vec<&str>) -> Properties {
    let list = |items: Vec<Properties>| {
        let dicts: Vec<std::collections::HashMap<String, OwnedVariant>> = items;
        value(dicts)
    };
    let servers = dns
        .into_iter()
        .map(|d| props(vec![("address", value(d))]))
        .collect();
    props(vec![
        ("AddressData", list(addresses)),
        ("Gateway", value(gateway)),
        ("NameserverData", list(servers)),
    ])
}

#[test]
fn a_wired_interface_is_read_with_its_cable_speed_and_address() {
    let found = link("/d/1", &device(1, 100), &wired(true, 1000)).unwrap();
    assert_eq!((found.path.as_str(), found.name.as_str()), ("/d/1", "eth0"));
    assert_eq!(found.state, LinkState::Connected);
    assert!(found.carrier);
    assert_eq!(found.speed_mbps, Some(1000));
    assert_eq!(found.mac, "AA:BB:CC:DD:EE:FF");
}

#[test]
fn an_interface_that_is_not_wired_is_left_out() {
    assert_eq!(link("/d/1", &device(2, 100), &wired(true, 1)), None);
    assert_eq!(link("/d/1", &props(vec![]), &wired(true, 1)), None);
}

#[test]
fn an_unplugged_interface_has_no_cable_and_no_speed() {
    let found = link("/d/1", &device(1, 20), &wired(false, 0)).unwrap();
    assert!(!found.carrier);
    assert_eq!(found.speed_mbps, None);
    assert_eq!(found.state, LinkState::Unavailable);
    assert!(
        !link("/d/1", &device(1, 20), &props(vec![]))
            .unwrap()
            .carrier
    );
}

#[test]
fn the_codes_of_the_state_fall_into_four_groups() {
    for (code, state) in [
        (10, LinkState::Unavailable),
        (30, LinkState::Disconnected),
        (40, LinkState::Connecting),
        (90, LinkState::Connecting),
        (100, LinkState::Connected),
        (110, LinkState::Disconnected),
        (120, LinkState::Disconnected),
        (999, LinkState::Unavailable),
    ] {
        assert_eq!(link_state(code), state, "code {code}");
    }
}

#[test]
fn the_ip_configuration_is_where_the_device_points_or_nowhere() {
    let with = props(vec![(
        "Ip4Config",
        value(ObjectPath::try_from("/ip/1").unwrap()),
    )]);
    assert_eq!(ip_config_path(&with), "/ip/1");
    let none = props(vec![(
        "Ip4Config",
        value(ObjectPath::try_from("/").unwrap()),
    )]);
    assert_eq!(ip_config_path(&none), "");
    assert_eq!(ip_config_path(&props(vec![])), "");
}

#[test]
fn addresses_the_gateway_and_name_servers_are_filled_in() {
    let mut found = blank("eth0", LinkState::Connected);
    let cfg = config(
        vec![entry("192.168.1.5", 24)],
        "192.168.1.1",
        vec!["1.1.1.1", "9.9.9.9"],
    );
    apply_ip(&mut found, &cfg);
    assert_eq!(found.addresses, ["192.168.1.5/24"]);
    assert_eq!(found.gateway.as_deref(), Some("192.168.1.1"));
    assert_eq!(found.dns, ["1.1.1.1", "9.9.9.9"]);
}

#[test]
fn what_is_not_an_address_or_has_an_impossible_prefix_is_left_out() {
    let mut found = blank("eth0", LinkState::Connected);
    let bad = vec![
        entry("not an ip", 24),
        entry("10.0.0.1", 33),
        entry("\x1b[2J", 8),
        entry("10.0.0.2", 8),
    ];
    apply_ip(&mut found, &config(bad, "evil", vec!["x", "8.8.8.8"]));
    assert_eq!(found.addresses, ["10.0.0.2/8"]);
    assert_eq!(found.gateway, None);
    assert_eq!(found.dns, ["8.8.8.8"]);
}

#[test]
fn the_number_of_addresses_is_bounded() {
    let mut found = blank("eth0", LinkState::Connected);
    let many = (0..20).map(|i| entry(&format!("10.0.0.{i}"), 24)).collect();
    apply_ip(&mut found, &config(many, "10.0.0.1", vec![]));
    assert_eq!(found.addresses.len(), MAX_ADDRESSES);
}

#[test]
fn a_missing_configuration_leaves_nothing() {
    let mut found = blank("eth0", LinkState::Connected);
    apply_ip(&mut found, &props(vec![]));
    assert!(found.addresses.is_empty() && found.dns.is_empty());
    assert_eq!(found.gateway, None);
}

fn settings(kind: &str, interface: Option<&str>) -> Settings {
    let mut connection = vec![("type", value(kind))];
    if let Some(name) = interface {
        connection.push(("interface-name", value(name)));
    }
    Settings::from([("connection".to_owned(), props(connection))])
}

#[test]
fn a_wired_profile_carries_its_interface_when_tied_to_one() {
    let tied = profile("/p/1", &settings("802-3-ethernet", Some("eth0"))).unwrap();
    assert_eq!(tied.interface.as_deref(), Some("eth0"));
    let loose = profile("/p/2", &settings("802-3-ethernet", None)).unwrap();
    assert_eq!(loose.interface, None);
    let empty = profile("/p/3", &settings("802-3-ethernet", Some(""))).unwrap();
    assert_eq!(empty.interface, None);
}

#[test]
fn a_profile_that_is_not_wired_is_left_out() {
    assert_eq!(profile("/p/1", &settings("802-11-wireless", None)), None);
    assert_eq!(profile("/p/1", &Settings::new()), None);
}
