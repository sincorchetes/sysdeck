use super::*;

fn uri(kind: Kind, host: &str, port: &str, resource: &str) -> Result<String, Refused> {
    DeviceUri::build(kind, host, port, resource).map(|uri| uri.to_string())
}

#[test]
fn each_kind_builds_the_uri_shown() {
    assert_eq!(
        uri(Kind::Ipps, "printer.lan", "", "").unwrap(),
        "ipps://printer.lan:631/ipp/print"
    );
    assert_eq!(
        uri(Kind::Ipp, "10.0.0.7", "8631", "/queues/a").unwrap(),
        "ipp://10.0.0.7:8631/queues/a"
    );
    assert_eq!(
        uri(Kind::Socket, "10.0.0.7", "", "ignored").unwrap(),
        "socket://10.0.0.7:9100"
    );
    assert_eq!(
        uri(Kind::Lpd, "print-1.example.org", "", "lp").unwrap(),
        "lpd://print-1.example.org:515/lp"
    );
}

#[test]
fn ipv6_is_written_in_brackets() {
    assert_eq!(
        uri(Kind::Socket, "fe80::1", "", "").unwrap(),
        "socket://[fe80::1]:9100"
    );
    assert_eq!(
        uri(Kind::Socket, "[2001:db8::7]", "9101", "").unwrap(),
        "socket://[2001:db8::7]:9101"
    );
    assert_eq!(
        uri(Kind::Socket, "[10.0.0.1]", "", "").unwrap(),
        "socket://10.0.0.1:9100"
    );
}

#[test]
fn hosts_that_could_change_the_uri_are_refused() {
    for host in [
        "",
        "a@b",
        "user:pw@host",
        "host#x",
        "host%20x",
        "host name",
        "host/path",
        "host:631",
        "-a.com",
        "a-.com",
        "a..com",
        ".a.com",
        "a.com.",
        "fe80::1%eth0",
        "[fe80::1",
        "ñ.com",
        "a\nb",
        "[not-an-ip]",
    ] {
        assert_eq!(Host::new(host), Err(Refused::Host), "{host:?}");
    }
}

#[test]
fn the_host_length_limits_hold_at_the_edge() {
    let label = "a".repeat(63);
    assert!(Host::new(&label).is_ok());
    assert!(Host::new(&"a".repeat(64)).is_err());
    let long = format!("{label}.{label}.{label}.{}", "b".repeat(61));
    assert_eq!(long.len(), 253);
    assert!(Host::new(&long).is_ok());
    assert!(Host::new(&format!("{long}c")).is_err());
}

#[test]
fn ports_are_one_to_65535() {
    for port in ["0", "65536", "-1", "+5", "1e3", "a", " 5", "99999999999"] {
        assert_eq!(Port::new(port), Err(Refused::Port), "{port:?}");
    }
    assert_eq!(Port::new("1"), Ok(Port(1)));
    assert_eq!(Port::new("65535"), Ok(Port(65535)));
    assert_eq!(
        uri(Kind::Ipp, "h", "0", ""),
        Err(Refused::Port),
        "port 0 is refused when typed"
    );
}

#[test]
fn queues_and_resources_stay_plain() {
    for bad in [
        "a b", "a?b", "a#b", "a%2f", "a/../b", "..", "a..b", "a;b", "ñ", "a\0b",
    ] {
        assert_eq!(uri(Kind::Lpd, "h", "", bad), Err(Refused::Queue), "{bad:?}");
        assert_eq!(
            uri(Kind::Ipp, "h", "", bad),
            Err(Refused::Resource),
            "{bad:?}"
        );
    }
    assert_eq!(uri(Kind::Lpd, "h", "", ""), Err(Refused::Queue));
    assert!(uri(Kind::Lpd, "h", "", &"q".repeat(127)).is_ok());
    assert!(uri(Kind::Lpd, "h", "", &"q".repeat(128)).is_err());
    assert!(uri(Kind::Ipp, "h", "", &"q".repeat(128)).is_err());
}

#[test]
fn defaults_and_warnings_follow_the_kind() {
    assert_eq!(Kind::Ipps.default_port(), 631);
    assert_eq!(Kind::Ipp.default_port(), 631);
    assert_eq!(Kind::Socket.default_port(), 9100);
    assert_eq!(Kind::Lpd.default_port(), 515);
    let plain: Vec<_> = Kind::ALL.iter().filter(|k| k.is_plain()).collect();
    assert_eq!(plain, [&Kind::Socket, &Kind::Lpd]);
    assert_eq!(Kind::ALL[0], Kind::Ipps);
}

#[test]
fn the_uri_never_carries_userinfo_or_a_foreign_scheme() {
    for kind in Kind::ALL {
        let text = uri(kind, "h.lan", "1234", "q").unwrap();
        assert!(!text.contains('@'));
        let scheme = text.split("://").next().unwrap();
        assert!(["ipps", "ipp", "socket", "lpd"].contains(&scheme));
    }
}

fn usb(make: &str, model: &str, serial: Option<&str>) -> Result<String, Refused> {
    DeviceUri::usb(make, model, serial).map(|uri| uri.to_string())
}

#[test]
fn a_usb_uri_is_built_as_cupsd_writes_it() {
    assert_eq!(
        usb("HP", "LaserJet 1020", Some("ABC123")).unwrap(),
        "usb://HP/LaserJet%201020?serial=ABC123"
    );
    assert_eq!(usb("HP", "P1102", None).unwrap(), "usb://HP/P1102");
    assert_eq!(usb(" HP ", "A  B", None).unwrap(), "usb://HP/A%20%20B");
}

#[test]
fn a_usb_uri_cannot_be_given_a_path_a_query_or_an_escape() {
    for bad in [
        "", "  ", "a/b", "a?b", "a%20b", "a#b", "a@b", "a:b", "ñ", "a\nb", "a\0b", "..",
    ] {
        assert_eq!(usb(bad, "x", None), Err(Refused::Usb), "make {bad:?}");
        assert_eq!(usb("x", bad, None), Err(Refused::Usb), "model {bad:?}");
    }
    for bad in ["", "a b", "a/b", "a&b=c", "a%20", "ñ"] {
        assert_eq!(
            usb("x", "y", Some(bad)),
            Err(Refused::Usb),
            "serial {bad:?}"
        );
    }
    assert!(usb(&"a".repeat(63), "y", None).is_ok());
    assert!(usb(&"a".repeat(64), "y", None).is_err());
    assert!(usb("x", "y", Some(&"1".repeat(63))).is_ok());
    assert!(usb("x", "y", Some(&"1".repeat(64))).is_err());
}
