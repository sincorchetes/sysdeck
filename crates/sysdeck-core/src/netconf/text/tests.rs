use super::*;

fn ip(text: &str) -> Ipv4Addr {
    text.parse().unwrap()
}

#[test]
fn an_address_is_read_with_spaces_around_it_ignored() {
    assert_eq!(parse_ip(" 10.0.0.1 "), Ok(ip("10.0.0.1")));
    for bad in ["", "10.0.0", "10.0.0.256", "a.b.c.d", "::1", "10.0.0.1/24"] {
        assert_eq!(parse_ip(bad), Err(ParseError::Address), "{bad:?}");
    }
}

#[test]
fn an_address_with_its_prefix_is_read() {
    let cidr = parse_cidr("192.168.1.5/24").unwrap();
    assert_eq!((cidr.address, cidr.prefix), (ip("192.168.1.5"), 24));
    assert_eq!(parse_cidr("10.0.0.0/0").unwrap().prefix, 0);
    assert_eq!(parse_cidr("10.0.0.1/32").unwrap().prefix, 32);
}

#[test]
fn a_prefix_must_be_written_and_be_a_number_up_to_thirty_two() {
    for bad in [
        "10.0.0.1",
        "10.0.0.1/",
        "10.0.0.1/33",
        "10.0.0.1/-1",
        "10.0.0.1/+8",
        "10.0.0.1/x",
    ] {
        assert_eq!(parse_cidr(bad), Err(ParseError::Prefix), "{bad:?}");
    }
    assert_eq!(parse_cidr("nope/24"), Err(ParseError::Address));
}

#[test]
fn lists_take_spaces_and_commas_and_nothing_is_an_empty_list() {
    assert_eq!(
        parse_ips("1.1.1.1, 9.9.9.9 8.8.8.8,"),
        Ok(vec![ip("1.1.1.1"), ip("9.9.9.9"), ip("8.8.8.8")])
    );
    assert_eq!(parse_ips("  "), Ok(vec![]));
    assert_eq!(parse_ips("1.1.1.1 oops"), Err(ParseError::Address));
    let both = parse_addresses("10.0.0.2/24, 192.168.1.5/16").unwrap();
    assert_eq!(both.len(), 2);
    assert_eq!(parse_addresses("10.0.0.2"), Err(ParseError::Prefix));
}

#[test]
fn text_that_is_too_long_is_refused_before_it_is_read() {
    let long = "1.1.1.1 ".repeat(100);
    assert_eq!(parse_ips(&long), Err(ParseError::TooLong));
    assert_eq!(parse_addresses(&long), Err(ParseError::TooLong));
    assert_eq!(parse_routes(&long), Err(ParseError::TooLong));
}

#[test]
fn a_route_says_where_it_leads_and_through_whom() {
    let routes =
        parse_routes("10.1.0.0/16 via 192.168.1.254; 172.16.0.0/12 via 192.168.1.253 metric 100")
            .unwrap();
    assert_eq!(routes.len(), 2);
    assert_eq!(routes[0].destination.to_string(), "10.1.0.0/16");
    assert_eq!(routes[0].next_hop, ip("192.168.1.254"));
    assert_eq!(routes[0].metric, None);
    assert_eq!(routes[1].metric, Some(100));
    assert_eq!(parse_routes(" ; "), Ok(vec![]));
}

#[test]
fn a_route_written_any_other_way_is_refused() {
    for bad in [
        "10.1.0.0/16",
        "10.1.0.0/16 via",
        "10.1.0.0/16 to 192.168.1.1",
        "10.1.0.0/16 via 192.168.1.1 metric",
        "10.1.0.0/16 via 192.168.1.1 metric x",
        "10.1.0.0/16 via 192.168.1.1 metric -1",
        "10.1.0.0/16 via 192.168.1.1 extra words here",
    ] {
        assert_eq!(parse_routes(bad), Err(ParseError::Route), "{bad:?}");
    }
    assert_eq!(
        parse_routes("10.1.0.0 via 192.168.1.1"),
        Err(ParseError::Prefix)
    );
    assert_eq!(
        parse_routes("10.1.0.0/16 via nope"),
        Err(ParseError::Address)
    );
}

#[test]
fn what_is_shown_reads_back_the_same() {
    let addresses = parse_addresses("192.168.1.5/24, 10.0.0.2/8").unwrap();
    assert_eq!(format_addresses(&addresses), "192.168.1.5/24, 10.0.0.2/8");
    assert_eq!(
        parse_addresses(&format_addresses(&addresses)),
        Ok(addresses)
    );
    let servers = parse_ips("1.1.1.1 9.9.9.9").unwrap();
    assert_eq!(format_ips(&servers), "1.1.1.1, 9.9.9.9");
    let routes =
        parse_routes("10.1.0.0/16 via 192.168.1.254 metric 100; 10.2.0.0/16 via 10.0.0.1").unwrap();
    assert_eq!(parse_routes(&format_routes(&routes)), Ok(routes));
}

#[test]
fn nothing_is_shown_as_an_empty_text() {
    assert_eq!(format_addresses(&[]), "");
    assert_eq!(format_ips(&[]), "");
    assert_eq!(format_routes(&[]), "");
}
