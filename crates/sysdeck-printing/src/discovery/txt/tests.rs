use super::*;

fn records(items: &[&str]) -> Vec<Vec<u8>> {
    items.iter().map(|item| item.as_bytes().to_vec()).collect()
}

#[test]
fn the_keys_in_use_are_read_and_keys_are_case_insensitive() {
    let txt = parse(&records(&[
        "RP=ipp/print",
        "TY=Acme One",
        "note=desk",
        "uuid=0F1E2D3C-4B5A-6978-8796-A5B4C3D2E1F0",
        "PDL=application/pdf",
        "urf=W8",
        "Color=T",
        "duplex=F",
        "adminurl=http://evil/",
    ]));
    assert_eq!(txt.resource.as_deref(), Some("ipp/print"));
    assert_eq!(txt.model.as_str(), "Acme One");
    assert_eq!(txt.note.as_str(), "desk");
    assert_eq!(
        txt.uuid.as_deref(),
        Some("0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0")
    );
    assert_eq!(txt.formats.as_str(), "application/pdf");
    assert_eq!(txt.urf.as_str(), "W8");
    assert_eq!((txt.color, txt.duplex), (Some(true), Some(false)));
}

#[test]
fn the_first_of_a_key_wins_and_a_string_without_a_value_is_an_empty_one() {
    let txt = parse(&records(&["ty=First", "ty=Second", "note"]));
    assert_eq!(txt.model.as_str(), "First");
    assert!(txt.note.is_empty());
}

#[test]
fn a_key_that_is_invalid_the_first_time_still_blocks_the_second() {
    let txt = parse(&records(&["rp=../x", "rp=ipp/print"]));
    assert_eq!(txt.resource, None);
}

#[test]
fn strings_that_are_too_long_are_skipped_and_only_so_many_are_read() {
    let long = format!("ty={}", "x".repeat(MOST_RECORD_BYTES));
    assert!(
        parse(&[long.into_bytes()]).model.is_empty(),
        "256 bytes is over"
    );
    let exact = format!("ty={}", "y".repeat(MOST_RECORD_BYTES - 3));
    assert!(
        !parse(&[exact.into_bytes()]).model.is_empty(),
        "255 bytes is the limit"
    );
    let mut many: Vec<Vec<u8>> = (0..MOST_RECORDS)
        .map(|n| format!("k{n}=v").into_bytes())
        .collect();
    many.push(b"ty=late".to_vec());
    assert!(parse(&many).model.is_empty(), "the 65th string is not read");
    many.remove(0);
    assert_eq!(parse(&many).model.as_str(), "late", "the 64th is");
}

#[test]
fn bytes_that_are_not_utf8_and_controls_do_not_get_through() {
    let txt = parse(&[b"ty=Ac\xffme\x1b[2J\x07".to_vec()]);
    assert!(
        !txt.model.as_str().contains(['\u{1b}', '\u{7}']),
        "{:?}",
        txt.model
    );
    assert!(txt.model.as_str().starts_with("Ac"));
}

#[test]
fn flags_are_true_false_or_unknown() {
    assert_eq!(flag("T"), Some(true));
    assert_eq!(flag("t"), Some(true));
    assert_eq!(flag("F"), Some(false));
    assert_eq!(flag("f"), Some(false));
    assert_eq!(flag(""), None);
    assert_eq!(flag("yes"), None);
}

#[test]
fn a_resource_is_the_charset_of_the_selector_and_at_most_127_long() {
    assert_eq!(resource("ipp/print").as_deref(), Some("ipp/print"));
    assert_eq!(
        resource("/ipp/print").as_deref(),
        Some("ipp/print"),
        "the first slash goes"
    );
    assert_eq!(resource("//ipp"), None, "only the first");
    assert_eq!(resource("a_b-c.d/e").as_deref(), Some("a_b-c.d/e"));
    for bad in [
        "", "/", "a..b", "a b", "a?b", "a#b", "a%20b", "a\\b", "é", "a\nb", "a:b", "a@b",
    ] {
        assert_eq!(resource(bad), None, "{bad:?}");
    }
    assert!(resource(&"a".repeat(127)).is_some());
    assert!(resource(&"a".repeat(128)).is_none());
    assert!(
        resource(&format!("/{}", "a".repeat(127))).is_some(),
        "the slash does not count"
    );
}

#[test]
fn a_uuid_has_the_form_of_one() {
    let good = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
    assert_eq!(uuid(good).as_deref(), Some(good));
    assert_eq!(uuid(&good.to_uppercase()).as_deref(), Some(good));
    assert_eq!(uuid(&good[..35]), None);
    assert_eq!(uuid(&format!("{good}0")), None);
    assert_eq!(uuid("g0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f"), None);
    assert_eq!(
        uuid(&"-".repeat(36)).as_deref(),
        Some(&*"-".repeat(36)),
        "form only: hex and hyphens"
    );
}

#[test]
fn a_host_is_a_dns_name_of_the_selector() {
    assert_eq!(host("printer.local").as_deref(), Some("printer.local"));
    assert_eq!(
        host("printer.local.").as_deref(),
        Some("printer.local"),
        "one final dot goes"
    );
    assert_eq!(host("a-b.c1").as_deref(), Some("a-b.c1"));
    assert_eq!(host("localhost").as_deref(), Some("localhost"));
    for bad in [
        "",
        ".",
        "..",
        "a..b",
        ".a",
        "a.b..",
        "-a.local",
        "a-.local",
        "a b",
        "a@b",
        "a%41",
        "a#b",
        "a/b",
        "a:80",
        "é.local",
        "a\n.local",
        "[::1]",
        "a;b",
    ] {
        assert_eq!(host(bad), None, "{bad:?}");
    }
}

#[test]
fn the_limits_of_a_host_are_63_a_label_and_253_in_all() {
    let label = "a".repeat(63);
    assert!(host(&label).is_some());
    assert!(host(&"a".repeat(64)).is_none());
    let long = format!("{label}.{label}.{label}.{}", "a".repeat(61));
    assert_eq!(long.len(), 253);
    assert!(host(&long).is_some());
    assert!(host(&format!("{long}a")).is_none());
}

#[test]
fn an_address_is_only_what_ip_addr_parses() {
    assert_eq!(address("192.168.1.2"), Some("192.168.1.2".parse().unwrap()));
    assert_eq!(address("fe80::1"), Some("fe80::1".parse().unwrap()));
    for bad in [
        "",
        "1.2.3",
        "1.2.3.4.5",
        "evil.local",
        "1.2.3.4 ",
        "[::1]",
        "::1%eth0",
        "999.1.1.1",
    ] {
        assert_eq!(address(bad), None, "{bad:?}");
    }
}
