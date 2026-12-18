use super::*;

#[test]
fn printer_names_accept_the_documented_alphabet() {
    for name in ["a", "Office_2.floor-3", "A".repeat(127).as_str(), "0"] {
        assert_eq!(PrinterName::new(name).unwrap().as_str(), name);
    }
}

#[test]
fn printer_names_refuse_everything_else() {
    let long = "a".repeat(128);
    for name in [
        "",
        " ",
        "a b",
        "a/b",
        "a#b",
        "a?b",
        "a%41",
        "é",
        "a\n",
        "a\0",
        "../x",
        "a@b",
        "a:b",
        long.as_str(),
    ] {
        assert!(PrinterName::new(name).is_err(), "{name:?}");
    }
}

#[test]
fn printer_names_display_and_compare() {
    let name = PrinterName::new("hp").unwrap();
    assert_eq!(name.to_string(), "hp");
    assert!(name < PrinterName::new("hq").unwrap());
}

#[test]
fn job_ids_are_positive() {
    assert_eq!(JobId::new(1).unwrap().get(), 1);
    assert_eq!(JobId::new(i32::MAX).unwrap().to_string(), "2147483647");
    for id in [0, -1, i32::MIN] {
        assert!(JobId::new(id).is_err(), "{id}");
    }
}

#[test]
fn mime_types_are_lowercase_type_slash_subtype() {
    for mime in [
        "application/pdf",
        "image/vnd.cups-raster",
        "application/vnd.cups-pdf",
        "text/plain",
        "a/b+c_d",
    ] {
        assert_eq!(MimeType::new(mime).unwrap().as_str(), mime);
    }
    let long = format!("a/{}", "b".repeat(126));
    assert!(MimeType::new(&long).is_err());
    assert!(MimeType::new(&long[..127]).is_ok());
    for mime in [
        "",
        "pdf",
        "/pdf",
        "a/",
        "a/b/c",
        "A/b",
        "a/B",
        "a b/c",
        "a/b\r\nX: y",
        "a/b;q=1",
        "a/b\0",
    ] {
        assert!(MimeType::new(mime).is_err(), "{mime:?}");
    }
}

#[test]
fn invalid_converts_to_the_error_of_the_crate() {
    let error: Error = PrinterName::new("a b").unwrap_err().into();
    assert_eq!(error, Error::Invalid("printer name"));
    assert_eq!(Invalid("job id").to_string(), "invalid job id");
}

#[test]
fn uris_keep_what_has_no_credentials() {
    for raw in [
        "ipp://printer.local:631/ipp/print",
        "usb://HP/LaserJet?serial=ABC123",
        "socket://10.0.0.5:9100",
        "file:/dev/null",
        "ipp://[fe80::1]/x",
        "mailto:a@b.c",
    ] {
        let uri = Uri::new(raw).unwrap();
        assert_eq!(uri.as_str(), raw);
        assert_eq!(uri.to_string(), raw);
    }
}

#[test]
fn uris_lose_their_credentials() {
    let cases = [
        ("ipp://user:pass@host/x", "ipp://host/x"),
        ("socket://u@host:9100", "socket://host:9100"),
        ("lpd://a:b@c@host/queue", "lpd://host/queue"),
        ("ipp://user:pa@ss@host", "ipp://host"),
        ("ipp://u:p@host?x=a@b", "ipp://host?x=a@b"),
        ("ipp://host/path@x", "ipp://host/path@x"),
        ("ipp://host#frag@x", "ipp://host#frag@x"),
    ];
    for (raw, shown) in cases {
        let uri = Uri::new(raw).unwrap();
        assert_eq!(uri.as_str(), shown);
        assert!(!uri.as_str().contains("pass"));
    }
}

#[test]
fn uri_scheme_is_read() {
    assert_eq!(Uri::new("ipps://h").unwrap().scheme(), "ipps");
    assert_eq!(Uri::new("a+b.c-d:x").unwrap().scheme(), "a+b.c-d");
}

#[test]
fn uris_refuse_what_is_not_a_uri() {
    let long = format!("ipp://h/{}", "a".repeat(4096));
    let at_limit = format!("ipp://h/{}", "a".repeat(4096 - 8));
    assert!(Uri::new(&long).is_err());
    assert_eq!(Uri::new(&at_limit).unwrap().as_str().len(), 4096);
    for raw in [
        "",
        "nocolon",
        ":x",
        "1ipp://h",
        "ip p://h",
        "ipp://h x",
        "ipp://h\n",
        "ipp://h\0",
        "ipp://é",
        "ipp://h\u{1b}[0m",
        "ip_p://h",
        "-a://h",
        "ipp\t://h",
    ] {
        assert!(Uri::new(raw).is_err(), "{raw:?}");
    }
}
