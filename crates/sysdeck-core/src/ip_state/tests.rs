use zbus::Variant;

use super::*;

fn value<'a, T>(v: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(v).try_to_owned().unwrap()
}

fn props(list: Vec<(&str, OwnedVariant)>) -> Properties {
    list.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn entry(address: &str, prefix: u32) -> Properties {
    props(vec![("address", value(address)), ("prefix", value(prefix))])
}

fn config(addresses: Vec<Properties>, gateway: &str, dns: Vec<&str>) -> Properties {
    let list = |items: Vec<Properties>| value(items);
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
fn an_ipv4_configuration_is_read_as_text() {
    let found = ipv4(
        &config(
            vec![entry("192.168.1.5", 24)],
            "192.168.1.1",
            vec!["1.1.1.1"],
        ),
        4,
    );
    assert_eq!(found.addresses, ["192.168.1.5/24"]);
    assert_eq!(found.gateway.as_deref(), Some("192.168.1.1"));
    assert_eq!(found.dns, ["1.1.1.1"]);
}

#[test]
fn what_is_not_an_address_or_has_an_impossible_prefix_is_left_out() {
    let found = ipv4(
        &config(
            vec![
                entry("nope", 24),
                entry("10.0.0.1", 33),
                entry("fd00::1", 64),
                entry("10.0.0.2", 8),
            ],
            "not a gateway",
            vec!["bad", "9.9.9.9"],
        ),
        4,
    );
    assert_eq!(found.addresses, ["10.0.0.2/8"]);
    assert_eq!(found.gateway, None);
    assert_eq!(found.dns, ["9.9.9.9"]);
}

#[test]
fn the_lists_are_cut_at_the_limit() {
    let many: Vec<Properties> = (1..=20)
        .map(|n| entry(&format!("10.0.0.{n}"), 24))
        .collect();
    assert_eq!(ipv4(&config(many, "", vec![]), 4).addresses.len(), 4);
}

#[test]
fn an_ipv6_configuration_is_read_with_its_name_servers_as_bytes() {
    let server: Vec<Vec<u8>> = vec!["fd00::53".parse::<Ipv6Addr>().unwrap().octets().to_vec()];
    let mut ip6 = config(
        vec![entry("fd00:1::5", 64), entry("10.0.0.1", 24)],
        "fd00:1::1",
        vec![],
    );
    ip6.insert("Nameservers".into(), value(server));
    let found = ipv6(&ip6, 4);
    assert_eq!(found.addresses, ["fd00:1::5/64"]);
    assert_eq!(found.gateway.as_deref(), Some("fd00:1::1"));
    assert_eq!(found.dns, ["fd00::53"]);
}

#[test]
fn nothing_there_is_nothing_read() {
    assert_eq!(ipv4(&Properties::new(), 4), IpState::default());
    assert_eq!(ipv6(&Properties::new(), 4), IpState::default());
}
