use std::net::Ipv4Addr;

use super::*;
use crate::netconf::model::Ipv4Settings;
use crate::netconf::model::{Cidr, Route};

fn ip(text: &str) -> Ipv4Addr {
    text.parse().unwrap()
}

fn cidr(text: &str, prefix: u8) -> Cidr {
    Cidr {
        address: ip(text),
        prefix,
    }
}

fn manual() -> Ipv4Settings {
    Ipv4Settings {
        method: Method::Manual,
        addresses: vec![cidr("192.168.1.5", 24)],
        gateway: Some(ip("192.168.1.1")),
        dns: vec![ip("1.1.1.1")],
        ..Ipv4Settings::default()
    }
}

fn route(destination: Cidr, next_hop: &str) -> Route {
    Route {
        destination,
        next_hop: ip(next_hop),
        metric: None,
    }
}

#[test]
fn a_complete_manual_configuration_is_accepted() {
    assert_eq!(validate(&manual()), Ok(()));
}

#[test]
fn automatic_settings_need_nothing_and_may_add_name_servers_and_routes() {
    let mut auto = Ipv4Settings::default();
    assert_eq!(validate(&auto), Ok(()));
    auto.dns = vec![ip("9.9.9.9")];
    auto.routes = vec![route(cidr("10.1.0.0", 16), "192.168.1.254")];
    assert_eq!(validate(&auto), Ok(()));
}

#[test]
fn addresses_and_a_gateway_need_the_manual_method() {
    for method in [Method::Auto, Method::LinkLocal, Method::Disabled] {
        let with_address = Ipv4Settings {
            method,
            addresses: vec![cidr("10.0.0.2", 24)],
            ..Ipv4Settings::default()
        };
        assert_eq!(validate(&with_address), Err(ConfigError::NotManual));
        let with_gateway = Ipv4Settings {
            method,
            gateway: Some(ip("10.0.0.1")),
            ..Ipv4Settings::default()
        };
        assert_eq!(validate(&with_gateway), Err(ConfigError::NotManual));
    }
}

#[test]
fn a_manual_configuration_without_an_address_is_refused() {
    let none = Ipv4Settings {
        method: Method::Manual,
        ..Ipv4Settings::default()
    };
    assert_eq!(validate(&none), Err(ConfigError::NoAddress));
}

#[test]
fn a_prefix_must_be_from_one_to_thirty_two() {
    for prefix in [0, 33, 255] {
        let mut bad = manual();
        bad.addresses = vec![cidr("192.168.1.5", prefix)];
        bad.gateway = None;
        assert_eq!(validate(&bad), Err(ConfigError::BadPrefix(prefix)));
    }
    let mut host = manual();
    host.addresses = vec![cidr("192.168.1.5", 32)];
    host.gateway = None;
    assert_eq!(validate(&host), Ok(()));
}

#[test]
fn addresses_nobody_can_have_are_refused_everywhere() {
    for bad in ["0.0.0.0", "127.0.0.1", "224.0.0.1", "255.255.255.255"] {
        let mut address = manual();
        address.addresses = vec![cidr(bad, 24)];
        address.gateway = None;
        assert_eq!(
            validate(&address),
            Err(ConfigError::Unusable(ip(bad).into())),
            "{bad}"
        );
        let mut dns = manual();
        dns.dns = vec![ip(bad)];
        assert_eq!(
            validate(&dns),
            Err(ConfigError::Unusable(ip(bad).into())),
            "{bad}"
        );
    }
}

#[test]
fn the_gateway_must_be_another_machine_on_the_same_network() {
    let mut own = manual();
    own.gateway = Some(ip("192.168.1.5"));
    assert_eq!(
        validate(&own),
        Err(ConfigError::GatewayIsOwn(ip("192.168.1.5").into()))
    );
    let mut far = manual();
    far.gateway = Some(ip("10.9.9.9"));
    assert_eq!(
        validate(&far),
        Err(ConfigError::GatewayOffLink(ip("10.9.9.9").into()))
    );
    let mut unusable = manual();
    unusable.gateway = Some(ip("0.0.0.0"));
    assert_eq!(
        validate(&unusable),
        Err(ConfigError::Unusable(ip("0.0.0.0").into()))
    );
}

#[test]
fn a_gateway_on_the_network_of_any_address_is_fine() {
    let mut two = manual();
    two.addresses.push(cidr("10.0.0.2", 8));
    two.gateway = Some(ip("10.0.0.1"));
    assert_eq!(validate(&two), Ok(()));
}

#[test]
fn each_list_is_bounded() {
    let mut addresses = manual();
    addresses.gateway = None;
    addresses.addresses = (0..=MAX_ADDRESSES)
        .map(|i| cidr(&format!("10.0.0.{}", i + 1), 24))
        .collect();
    assert_eq!(
        validate(&addresses),
        Err(ConfigError::TooMany(Kind::Addresses))
    );
    let mut dns = manual();
    dns.dns = vec![ip("1.1.1.1"); MAX_DNS + 1];
    assert_eq!(validate(&dns), Err(ConfigError::TooMany(Kind::Dns)));
    let mut routes = manual();
    routes.routes = vec![route(cidr("10.1.0.0", 16), "192.168.1.254"); MAX_ROUTES + 1];
    assert_eq!(validate(&routes), Err(ConfigError::TooMany(Kind::Routes)));
}

#[test]
fn a_route_needs_a_real_network_a_usable_next_hop_and_is_never_the_default_route() {
    let mut routes = manual();
    routes.routes = vec![route(cidr("10.1.0.0", 16), "192.168.1.254")];
    assert_eq!(validate(&routes), Ok(()));
    for destination in [
        cidr("10.1.0.1", 16),
        cidr("0.0.0.0", 0),
        cidr("10.0.0.0", 33),
    ] {
        routes.routes = vec![route(destination, "192.168.1.254")];
        assert_eq!(validate(&routes), Err(ConfigError::BadDestination));
    }
    routes.routes = vec![route(cidr("10.1.0.0", 16), "0.0.0.0")];
    assert_eq!(
        validate(&routes),
        Err(ConfigError::Unusable(ip("0.0.0.0").into()))
    );
}

fn ip6(text: &str) -> std::net::Ipv6Addr {
    text.parse().unwrap()
}

fn manual6() -> crate::netconf::model::Ipv6Settings {
    crate::netconf::model::Ipv6Settings {
        method: Method::Manual,
        addresses: vec![Cidr {
            address: ip6("fd00:1::5"),
            prefix: 64,
        }],
        gateway: Some(ip6("fd00:1::1")),
        dns: vec![ip6("2606:4700:4700::1111")],
        ..Default::default()
    }
}

#[test]
fn a_complete_manual_ipv6_configuration_is_accepted() {
    assert_eq!(validate(&manual6()), Ok(()));
}

#[test]
fn ipv6_prefixes_go_up_to_a_hundred_and_twenty_eight() {
    let mut settings = manual6();
    settings.addresses[0].prefix = 128;
    settings.gateway = None;
    assert_eq!(validate(&settings), Ok(()));
    settings.addresses[0].prefix = 129;
    assert_eq!(validate(&settings), Err(ConfigError::BadPrefix(129)));
}

#[test]
fn a_link_local_gateway_needs_no_shared_network_but_a_global_one_does() {
    let mut settings = manual6();
    settings.gateway = Some(ip6("fe80::1"));
    assert_eq!(validate(&settings), Ok(()));
    settings.gateway = Some(ip6("2001:db8::1"));
    assert_eq!(
        validate(&settings),
        Err(ConfigError::GatewayOffLink(ip6("2001:db8::1").into()))
    );
    settings.gateway = Some(ip6("fd00:1::5"));
    assert!(matches!(
        validate(&settings),
        Err(ConfigError::GatewayIsOwn(_))
    ));
}

#[test]
fn unusable_ipv6_addresses_are_refused() {
    for bad in ["::", "::1", "ff02::1"] {
        let mut settings = manual6();
        settings.dns = vec![ip6(bad)];
        assert_eq!(
            validate(&settings),
            Err(ConfigError::Unusable(ip6(bad).into())),
            "{bad}"
        );
    }
}

#[test]
fn each_family_has_the_methods_it_has() {
    for method in [Method::Dhcp, Method::Ignore] {
        let v6 = crate::netconf::model::Ipv6Settings {
            method,
            ..Default::default()
        };
        assert_eq!(validate(&v6), Ok(()), "{method:?}");
        let v4 = Ipv4Settings {
            method,
            ..Default::default()
        };
        assert_eq!(validate(&v4), Err(ConfigError::BadMethod), "{method:?}");
    }
}

#[test]
fn ipv6_routes_start_at_a_network_and_are_never_the_default_route() {
    let route = |destination, hop| crate::netconf::model::Route {
        destination,
        next_hop: ip6(hop),
        metric: None,
    };
    let net = |text, prefix| Cidr {
        address: ip6(text),
        prefix,
    };
    let mut settings = manual6();
    settings.routes = vec![route(net("fd00:9::", 48), "fd00:1::2")];
    assert_eq!(validate(&settings), Ok(()));
    for destination in [net("fd00:9::1", 48), net("::", 0), net("fd00:9::", 129)] {
        settings.routes = vec![route(destination, "fd00:1::2")];
        assert_eq!(validate(&settings), Err(ConfigError::BadDestination));
    }
}
