use std::net::{Ipv4Addr, Ipv6Addr};

use super::*;

fn v4(text: &str) -> Ipv4Addr {
    text.parse().unwrap()
}

fn v6(text: &str) -> Ipv6Addr {
    text.parse().unwrap()
}

#[test]
fn each_family_knows_its_size_its_section_and_its_methods() {
    assert_eq!((Ipv4Addr::BITS, Ipv4Addr::SECTION), (32, "ipv4"));
    assert_eq!((Ipv6Addr::BITS, Ipv6Addr::SECTION), (128, "ipv6"));
    assert!(!Ipv4Addr::METHODS.contains(&Method::Dhcp));
    assert!(!Ipv4Addr::METHODS.contains(&Method::Ignore));
    for method in [Method::Dhcp, Method::Ignore, Method::Manual, Method::Auto] {
        assert!(Ipv6Addr::METHODS.contains(&method));
    }
}

#[test]
fn an_address_is_a_number() {
    assert_eq!(v4("0.0.1.0").bits(), 256);
    assert_eq!(v6("::1:0").bits(), 0x1_0000);
}

#[test]
fn addresses_nobody_can_have_are_not_usable() {
    for bad in ["0.0.0.0", "127.0.0.1", "224.0.0.1", "255.255.255.255"] {
        assert!(!v4(bad).usable(), "{bad}");
    }
    assert!(v4("192.168.1.5").usable());
    for bad in ["::", "::1", "ff02::1"] {
        assert!(!v6(bad).usable(), "{bad}");
    }
    assert!(v6("fd00::5").usable() && v6("fe80::1").usable());
}

#[test]
fn only_the_ipv6_link_local_range_is_link_local() {
    assert!(v6("fe80::1").is_link_local() && v6("febf::1").is_link_local());
    assert!(!v6("fec0::1").is_link_local() && !v6("fd00::1").is_link_local());
    assert!(!v4("169.254.1.1").is_link_local());
}

fn section(pairs: Vec<(&str, OwnedVariant)>) -> Section {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

#[test]
fn name_servers_survive_being_written_and_read_in_both_families() {
    let servers4 = [v4("1.1.1.1"), v4("9.9.9.9")];
    let read4 = Ipv4Addr::dns_from_section(
        &section(vec![("dns", Ipv4Addr::dns_to_variant(&servers4))]),
        8,
    );
    assert_eq!(read4, servers4);
    let servers6 = [v6("2606:4700:4700::1111"), v6("fd00::53")];
    let read6 = Ipv6Addr::dns_from_section(
        &section(vec![("dns", Ipv6Addr::dns_to_variant(&servers6))]),
        8,
    );
    assert_eq!(read6, servers6);
}

#[test]
fn the_list_of_name_servers_is_cut_at_the_limit() {
    let many = vec![v6("fd00::53"); 20];
    let read =
        Ipv6Addr::dns_from_section(&section(vec![("dns", Ipv6Addr::dns_to_variant(&many))]), 8);
    assert_eq!(read.len(), 8);
}

#[test]
fn an_ipv6_server_that_is_not_sixteen_bytes_is_left_out() {
    let short: Vec<Vec<u8>> = vec![vec![1, 2, 3], v6("fd00::53").octets().to_vec()];
    let read = Ipv6Addr::dns_from_section(&section(vec![("dns", owned(short))]), 8);
    assert_eq!(read, [v6("fd00::53")]);
}

#[test]
fn the_newer_list_is_used_when_the_old_one_is_missing() {
    let data = owned(vec!["8.8.8.8".to_owned(), "nope".to_owned()]);
    assert_eq!(
        Ipv4Addr::dns_from_section(&section(vec![("dns-data", data)]), 8),
        [v4("8.8.8.8")]
    );
    let data = owned(vec!["fd00::53".to_owned(), "8.8.8.8".to_owned()]);
    assert_eq!(
        Ipv6Addr::dns_from_section(&section(vec![("dns-data", data)]), 8),
        [v6("fd00::53")]
    );
}
