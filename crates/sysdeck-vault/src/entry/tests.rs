use super::*;

fn valid() -> Entry {
    let mut entry = Entry::new(Kind::Password, "Bank", "hunter2");
    entry.id = "0123456789abcdef0123456789abcdef".into();
    entry.attributes.insert("user".into(), "ana".into());
    entry
}

#[test]
fn an_entry_within_the_limits_is_taken() {
    assert_eq!(valid().check(), Ok(()));
    let mut full = valid();
    full.name = "n".repeat(MAX_NAME);
    full.attributes.clear();
    full.secret = Zeroizing::new("s\n".repeat(MAX_SECRET / 2));
    full.notes = Zeroizing::new("line\twith a tab\nand another\n".into());
    for n in 0..MAX_ATTRIBUTES {
        full.attributes
            .insert(format!("a{n}"), "v".repeat(MAX_ATTRIBUTE_VALUE));
    }
    assert_eq!(full.check(), Ok(()));
}

#[test]
fn an_id_is_32_lowercase_hex_digits() {
    for bad in [
        "",
        "0123",
        &"g".repeat(32),
        &"A".repeat(32),
        &"0".repeat(33),
        &"0".repeat(31),
    ] {
        let mut entry = valid();
        entry.id = bad.to_owned();
        assert_eq!(entry.check(), Err(Invalid::Id), "{bad:?}");
    }
    assert!(is_id(&"0".repeat(32)) && is_id(&"f".repeat(32)));
}

#[test]
fn the_name_is_text_that_is_not_empty_nor_long_nor_made_of_controls() {
    for bad in ["", "a\nb", "a\u{7}", &"n".repeat(MAX_NAME + 1)] {
        let mut entry = valid();
        entry.name = bad.to_owned();
        assert_eq!(entry.check(), Err(Invalid::Name), "{bad:?}");
    }
}

#[test]
fn the_attributes_are_few_and_named_in_lowercase_and_hold_text() {
    let attribute = |name: &str, value: &str| {
        let mut entry = valid();
        entry.attributes.insert(name.to_owned(), value.to_owned());
        entry.check()
    };
    assert_eq!(attribute("url", "https://example.org"), Ok(()));
    assert_eq!(attribute("a.b_c-d9", ""), Ok(()));
    for name in [
        "",
        "User",
        "has space",
        "ñ",
        &"a".repeat(MAX_ATTRIBUTE_NAME + 1),
    ] {
        assert_eq!(attribute(name, "v"), Err(Invalid::Attributes), "{name:?}");
    }
    assert_eq!(attribute("a", "x\ny"), Err(Invalid::Attributes));
    assert_eq!(
        attribute("a", &"v".repeat(MAX_ATTRIBUTE_VALUE + 1)),
        Err(Invalid::Attributes)
    );
    let mut many = valid();
    for n in 0..=MAX_ATTRIBUTES {
        many.attributes.insert(format!("a{n}"), "v".into());
    }
    assert_eq!(many.check(), Err(Invalid::Attributes));
}

#[test]
fn the_secret_and_the_notes_are_bounded_and_have_no_control_characters_but_the_line() {
    let mut entry = valid();
    entry.secret = Zeroizing::new("a\u{7}b".into());
    assert_eq!(entry.check(), Err(Invalid::Secret));
    entry.secret = Zeroizing::new("a".repeat(MAX_SECRET + 1));
    assert_eq!(entry.check(), Err(Invalid::Secret));
    entry.secret = Zeroizing::new(String::new());
    assert_eq!(entry.check(), Ok(()), "an entry may have no secret yet");
    entry.notes = Zeroizing::new("n".repeat(MAX_NOTES + 1));
    assert_eq!(entry.check(), Err(Invalid::Notes));
    entry.notes = Zeroizing::new("a\u{7}".into());
    assert_eq!(entry.check(), Err(Invalid::Notes));
}

#[test]
fn a_one_time_code_has_to_be_one_that_can_be_made() {
    let mut entry = valid();
    entry.kind = Kind::Totp;
    entry.secret = Zeroizing::new("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".into());
    assert_eq!(entry.check(), Ok(()));
    assert_eq!(entry.totp().unwrap().hotp(0), "755224");
    entry.secret =
        Zeroizing::new("otpauth://totp/x?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8".into());
    assert_eq!(entry.check(), Ok(()));
    assert_eq!(entry.totp().unwrap().digits, 8);
    for bad in [
        "",
        "not base32!",
        "otpauth://hotp/x?secret=GEZDGNBVGY3TQOJQ",
        "MZXW6YTB",
    ] {
        entry.secret = Zeroizing::new(bad.into());
        assert_eq!(entry.check(), Err(Invalid::Secret), "{bad:?}");
    }
    // The same text in an entry of another kind is only a secret.
    entry.kind = Kind::Secret;
    entry.secret = Zeroizing::new("not base32!".into());
    assert_eq!(entry.check(), Ok(()));
}

#[test]
fn nothing_shows_the_secret_or_the_notes() {
    let mut entry = valid();
    entry.notes = Zeroizing::new("private note".into());
    let shown = format!("{entry:?}");
    assert!(
        !shown.contains("hunter2") && !shown.contains("private note"),
        "{shown}"
    );
    assert!(shown.contains("Bank") && shown.contains("hidden"));
}

#[test]
fn notes_are_text_with_lines_and_tabs_and_not_more_than_the_limit() {
    let mut entry = valid();
    entry.notes = Zeroizing::new("plain\n\tnotes".into());
    assert_eq!(entry.check(), Ok(()));
    entry.notes = Zeroizing::new("n".repeat(MAX_NOTES));
    assert_eq!(entry.check(), Ok(()));
    entry.notes = Zeroizing::new("n".repeat(MAX_NOTES + 1));
    assert_eq!(entry.check(), Err(Invalid::Notes));
    entry.notes = Zeroizing::new("bell\u{7}".into());
    assert_eq!(entry.check(), Err(Invalid::Notes));
}

#[test]
fn a_kind_is_said_and_read_by_its_word() {
    for kind in [Kind::Password, Kind::Secret, Kind::Totp, Kind::Network] {
        assert_eq!(Kind::parse(kind.name()), Some(kind));
    }
    assert_eq!(Kind::parse("Password"), None);
    assert_eq!(Kind::parse(""), None);
    assert_eq!(Kind::Totp.name(), "totp");
}
