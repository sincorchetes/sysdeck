use super::*;

fn bad(entries: &[Vec<u8>]) -> WireError {
    decode(&raw(entries)).unwrap_err()
}

#[test]
fn nothing_is_not_a_message() {
    assert_eq!(decode(&[]), Err(WireError::Truncated));
    assert_eq!(decode(&[1]), Err(WireError::Truncated));
    assert_eq!(decode(&[1, 1, 0, 0, 0, 0, 0, 1]), Err(WireError::Truncated));
}

#[test]
fn versions_other_than_one_and_two_are_refused() {
    for (major, minor) in [(0, 0), (0, 9), (3, 0), (255, 255)] {
        let mut bytes = raw(&[]);
        bytes[0] = major;
        bytes[1] = minor;
        assert_eq!(decode(&bytes), Err(WireError::BadVersion(major, minor)));
    }
}

#[test]
fn every_prefix_of_a_valid_message_is_an_error() {
    let value = Value::Collection(vec![Member {
        name: "n".into(),
        values: vec![Value::Integer(1)],
    }]);
    let message = message(vec![Group::new(
        GroupKind::Printer,
        vec![
            Attribute::keywords("k", &["a", "b"]),
            Attribute::single("c", value),
        ],
    )]);
    let bytes = encode(&message).unwrap();
    for cut in 0..bytes.len() {
        assert!(decode(&bytes[..cut]).is_err(), "prefix of {cut} bytes");
    }
    assert!(decode(&bytes).is_ok());
}

#[test]
fn a_length_larger_than_what_is_left_is_truncation_not_an_allocation() {
    let mut bytes = raw(&[]);
    bytes.pop();
    bytes.extend([0x44, 0xFF, 0xFF]);
    assert_eq!(decode(&bytes), Err(WireError::Truncated));
    let mut bytes = raw(&[]);
    bytes.pop();
    bytes.extend([0x44, 0, 1, b'k', 0xFF, 0xFF, b'x']);
    assert_eq!(decode(&bytes), Err(WireError::Truncated));
}

#[test]
fn group_tags_that_do_not_exist_are_refused() {
    for tag in [0x00, 0x0B, 0x0F] {
        let mut bytes = raw(&[]);
        bytes[8] = tag;
        assert_eq!(decode(&bytes), Err(WireError::BadTag(tag)));
    }
}

#[test]
fn a_value_before_any_group_is_misplaced() {
    let mut bytes = vec![1, 1, 0, 0x0B, 0, 0, 0, 1];
    bytes.extend(entry(0x21, "n", &[0, 0, 0, 1]));
    bytes.push(0x03);
    assert!(matches!(decode(&bytes), Err(WireError::Misplaced(_))));
}

#[test]
fn an_additional_value_with_nothing_before_it_is_misplaced() {
    assert!(matches!(
        bad(&[entry(0x21, "", &[0, 0, 0, 1])]),
        WireError::Misplaced(_)
    ));
}

#[test]
fn a_message_that_never_ends_is_truncated() {
    let mut bytes = raw(&[entry(0x21, "n", &[0, 0, 0, 1])]);
    bytes.pop();
    assert_eq!(decode(&bytes), Err(WireError::Truncated));
}

#[test]
fn scalars_with_the_wrong_length_are_refused() {
    assert!(matches!(
        bad(&[entry(0x21, "n", &[0, 0, 1])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x21, "n", &[0, 0, 0, 0, 1])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x23, "n", &[])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x22, "n", &[])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x22, "n", &[1, 1])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x22, "n", &[2])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x31, "n", &[0; 10])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x31, "n", &[0; 12])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x32, "n", &[0; 8])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x32, "n", &[0; 10])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x33, "n", &[0; 7])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[entry(0x33, "n", &[0; 9])]),
        WireError::BadLength(_)
    ));
}

#[test]
fn out_of_band_values_carry_no_payload() {
    for tag in [0x10, 0x12, 0x13] {
        assert!(decode(&raw(&[entry(tag, "n", &[])])).is_ok());
        assert!(matches!(
            bad(&[entry(tag, "n", &[0])]),
            WireError::BadLength(_)
        ));
    }
}

#[test]
fn tags_that_are_not_values_of_a_response_are_refused() {
    for tag in [
        0x11, 0x14, 0x15, 0x16, 0x17, 0x20, 0x24, 0x40, 0x43, 0x4A, 0x37, 0x4B, 0x7F, 0xFF,
    ] {
        assert_eq!(
            bad(&[entry(tag, "n", &[])]),
            WireError::BadTag(tag),
            "tag {tag:#x}"
        );
    }
}

#[test]
fn nul_and_bad_utf8_in_text_are_refused() {
    for tag in [0x41, 0x42, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49] {
        assert!(matches!(
            bad(&[entry(tag, "n", b"a\0b")]),
            WireError::BadText(_)
        ));
        assert!(matches!(
            bad(&[entry(tag, "n", &[0xC3, 0x28])]),
            WireError::BadText(_)
        ));
        assert!(matches!(
            bad(&[entry(tag, "n", &[0xFF, 0xFE])]),
            WireError::BadText(_)
        ));
    }
}

#[test]
fn attribute_names_are_printable_ascii() {
    for name in ["a b", "a\0", "é", "a\n", "a\u{1b}", "\x7f"] {
        assert!(
            matches!(
                bad(&[entry(0x21, name, &[0, 0, 0, 1])]),
                WireError::BadText(_)
            ),
            "{name:?}"
        );
    }
    assert!(decode(&raw(&[entry(0x21, "printer-state-reasons", &[0, 0, 0, 1])])).is_ok());
}

#[test]
fn text_with_language_must_add_up() {
    let cases: [&[u8]; 5] = [
        &[0, 2, b'e', b'n', 0, 5, b'h', b'i'],
        &[0, 2, b'e', b'n', 0, 2, b'h', b'i', b'!'],
        &[0, 9, b'e'],
        &[0],
        &[0, 1, 0xFF, 0, 1, b'x'],
    ];
    for payload in cases {
        assert!(
            decode(&raw(&[entry(0x35, "t", payload)])).is_err(),
            "{payload:?}"
        );
    }
}

#[test]
fn collections_with_bad_structure_are_refused() {
    let begin = || entry(0x34, "c", &[]);
    let member = |n: &str| entry(0x4A, "", n.as_bytes());
    let end = || entry(0x37, "", &[]);
    let int = || entry(0x21, "", &[0, 0, 0, 1]);
    assert!(matches!(
        bad(&[entry(0x34, "c", &[0])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[begin(), member("m"), end()]),
        WireError::Empty(_)
    ));
    assert!(matches!(
        bad(&[begin(), int(), end()]),
        WireError::BadTag(0x21)
    ));
    assert!(matches!(
        bad(&[
            begin(),
            member("m"),
            entry(0x21, "named", &[0, 0, 0, 1]),
            end()
        ]),
        WireError::Misplaced(_)
    ));
    assert!(matches!(
        bad(&[begin(), entry(0x4A, "named", b"m"), int(), end()]),
        WireError::Misplaced(_)
    ));
    assert!(matches!(
        bad(&[begin(), member("m b"), int(), end()]),
        WireError::BadText(_)
    ));
    assert!(matches!(
        bad(&[begin(), member("m"), int(), entry(0x37, "", &[1])]),
        WireError::BadLength(_)
    ));
    assert!(matches!(
        bad(&[begin(), member("m"), int()]),
        WireError::Truncated
    ));
    assert!(matches!(bad(&[begin()]), WireError::Truncated));
    assert!(matches!(
        bad(&[entry(0x37, "", &[])]),
        WireError::BadTag(0x37)
    ));
    assert!(matches!(
        bad(&[begin(), end(), end()]),
        WireError::BadTag(0x37)
    ));
}
