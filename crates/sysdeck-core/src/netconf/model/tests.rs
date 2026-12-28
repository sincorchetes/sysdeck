use std::net::Ipv6Addr;

use super::*;

fn cidr(text: &str, prefix: u8) -> Cidr {
    Cidr {
        address: text.parse().unwrap(),
        prefix,
    }
}

#[test]
fn a_method_is_known_by_the_name_networkmanager_gives_it() {
    for method in [
        Method::Auto,
        Method::Manual,
        Method::LinkLocal,
        Method::Disabled,
    ] {
        assert_eq!(Method::from_name(method.name()), Some(method));
    }
    assert_eq!(Method::from_name("shared"), None);
    assert_eq!(Method::default(), Method::Auto);
}

#[test]
fn a_prefix_stands_for_a_mask() {
    assert_eq!(cidr("10.0.0.0", 8).mask(), 0xff00_0000);
    assert_eq!(cidr("10.0.0.0", 24).mask(), 0xffff_ff00);
    assert_eq!(cidr("10.0.0.1", 32).mask(), u128::from(u32::MAX));
    assert_eq!(cidr("0.0.0.0", 0).mask(), 0);
}

#[test]
fn an_address_is_in_a_network_when_the_network_part_matches() {
    let net = cidr("192.168.1.5", 24);
    assert!(net.contains("192.168.1.200".parse().unwrap()));
    assert!(!net.contains("192.168.2.1".parse().unwrap()));
    assert!(cidr("10.0.0.1", 32).contains("10.0.0.1".parse().unwrap()));
    assert!(!cidr("10.0.0.1", 32).contains("10.0.0.2".parse().unwrap()));
}

#[test]
fn only_an_address_without_host_bits_is_the_start_of_a_network() {
    assert!(cidr("10.1.0.0", 16).is_network());
    assert!(!cidr("10.1.0.1", 16).is_network());
    assert!(cidr("10.1.0.1", 32).is_network());
}

#[test]
fn an_address_prints_with_its_prefix() {
    assert_eq!(cidr("192.168.1.5", 24).to_string(), "192.168.1.5/24");
}

fn cidr6(text: &str, prefix: u8) -> Cidr<Ipv6Addr> {
    Cidr {
        address: text.parse().unwrap(),
        prefix,
    }
}

#[test]
fn an_ipv6_prefix_stands_for_a_mask_of_up_to_a_hundred_and_twenty_eight_bits() {
    assert_eq!(cidr6("fd00::", 0).mask(), 0);
    assert_eq!(cidr6("fd00::", 64).mask(), u128::MAX << 64);
    assert_eq!(cidr6("fd00::1", 128).mask(), u128::MAX);
    assert_eq!(
        cidr6("fd00::1", 255).mask(),
        u128::MAX,
        "too long is the whole address"
    );
}

#[test]
fn ipv6_addresses_are_in_a_network_by_their_prefix() {
    let net = cidr6("fd00:1::5", 64);
    assert!(net.contains("fd00:1::ffff".parse().unwrap()));
    assert!(!net.contains("fd00:1:0:1::1".parse().unwrap()));
    assert!(cidr6("fd00:1::", 64).is_network());
    assert!(!cidr6("fd00:1::1", 64).is_network());
    assert!(cidr6("fd00:1::1", 128).is_network());
    assert_eq!(cidr6("fd00::5", 64).to_string(), "fd00::5/64");
}

#[test]
fn the_methods_only_ipv6_has_are_known_by_name() {
    assert_eq!(Method::from_name("dhcp"), Some(Method::Dhcp));
    assert_eq!(Method::from_name("ignore"), Some(Method::Ignore));
    assert_eq!(Method::Dhcp.name(), "dhcp");
    assert_eq!(IpConfig::default().v6.method, Method::Auto);
}

#[test]
fn a_mask_of_an_ipv4_prefix_does_not_leak_into_the_upper_bits() {
    assert_eq!(cidr("10.0.0.0", 8).mask() >> 32, 0);
}

#[test]
fn a_host_bit_anywhere_under_the_prefix_is_not_the_start_of_a_network() {
    assert!(!cidr("10.0.1.0", 8).is_network());
    assert!(!cidr("10.128.0.0", 8).is_network());
    assert!(cidr("10.0.0.0", 8).is_network());
}
