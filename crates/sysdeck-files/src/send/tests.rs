use super::*;

#[test]
fn an_address_is_six_pairs_of_hexadecimal_digits() {
    assert!(valid_address("AA:bb:00:11:22:3F"));
    for bad in [
        "",
        "AA:BB:CC:DD:EE",
        "AA:BB:CC:DD:EE:FF:00",
        "AA:BB:CC:DD:EE:GG",
        "AABBCCDDEEFF",
        "A:BB:CC:DD:EE:FF",
        "AA:BB:CC:DD:EE:F\n",
    ] {
        assert!(!valid_address(bad), "{bad:?}");
    }
}

#[test]
fn a_cancel_is_shared_by_its_clones_and_equal_only_to_them() {
    let one = Cancel::default();
    let same = one.clone();
    assert!(!same.is_cancelled());
    one.cancel();
    assert!(same.is_cancelled());
    assert_eq!(one, same);
    assert_ne!(one, Cancel::default());
}

#[test]
fn addresses_are_taken_apart_by_commas_semicolons_and_spaces() {
    assert_eq!(parse_addresses(""), Some(vec![]));
    assert_eq!(
        parse_addresses("ana@example.com, bob@example.org;eve@x.io  zed@y.es"),
        Some(vec![
            "ana@example.com".into(),
            "bob@example.org".into(),
            "eve@x.io".into(),
            "zed@y.es".into()
        ])
    );
}

#[test]
fn what_cannot_be_an_address_makes_the_whole_list_wrong() {
    for bad in [
        "ana",
        "@example.com",
        "ana@",
        "a@b@c",
        "ana@exa\u{7}mple.com",
        "ñ@example.com",
        "ana@example.com, nobody",
    ] {
        assert_eq!(parse_addresses(bad), None, "{bad:?}");
    }
    let many = (0..=MAX_ADDRESSES)
        .map(|n| format!("a{n}@x.io"))
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(parse_addresses(&many), None);
    let long = format!("{}@x.io", "a".repeat(260));
    assert_eq!(parse_addresses(&long), None);
}
