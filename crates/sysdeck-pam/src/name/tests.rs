use super::*;

#[test]
fn a_plain_service_name_is_kept() {
    for good in ["sysdeck-entry", "login", "a.b_c-1", "x"] {
        assert_eq!(Service::new(good).unwrap().as_str(), good);
    }
}

#[test]
fn a_service_name_cannot_reach_another_file() {
    for bad in [
        "../login",
        "a/b",
        "/etc/passwd",
        ".hidden",
        "..",
        "two words",
        "a\0b",
        "caf\u{e9}",
        "a;b",
    ] {
        assert_eq!(Service::new(bad), Err(InvalidName::NotAllowed), "{bad:?}");
    }
}

#[test]
fn a_service_name_has_its_length_limits() {
    assert_eq!(Service::new(""), Err(InvalidName::Empty));
    assert!(Service::new(&"s".repeat(MAX_SERVICE)).is_ok());
    assert_eq!(
        Service::new(&"s".repeat(MAX_SERVICE + 1)),
        Err(InvalidName::TooLong)
    );
}

#[test]
fn a_user_name_may_be_anything_without_control_characters() {
    for good in [
        "ana",
        "ana.garcia",
        "jos\u{e9}",
        "DOMAIN\\ana",
        "ana@example.org",
    ] {
        assert_eq!(UserName::new(good).unwrap().as_str(), good);
    }
}

#[test]
fn a_user_name_with_a_control_character_is_refused() {
    for bad in ["a\0b", "a\nb", "a\u{1b}[2Jb", "\t", "a\u{7f}", "a\u{85}b"] {
        assert_eq!(UserName::new(bad), Err(InvalidName::NotAllowed), "{bad:?}");
    }
}

#[test]
fn a_user_name_has_its_length_limits_in_bytes() {
    assert_eq!(UserName::new(""), Err(InvalidName::Empty));
    assert!(UserName::new(&"u".repeat(MAX_USER)).is_ok());
    assert_eq!(
        UserName::new(&"u".repeat(MAX_USER + 1)),
        Err(InvalidName::TooLong)
    );
    // 128 characters of two bytes are 256 bytes, and one more is over.
    assert!(UserName::new(&"\u{e9}".repeat(MAX_USER / 2)).is_ok());
    assert_eq!(
        UserName::new(&"\u{e9}".repeat(MAX_USER / 2 + 1)),
        Err(InvalidName::TooLong)
    );
}

#[test]
fn the_c_string_is_the_whole_name_and_nothing_else() {
    assert_eq!(
        Service::new("login").unwrap().to_c_string().as_bytes(),
        b"login"
    );
    assert_eq!(
        UserName::new("ana")
            .unwrap()
            .to_c_string()
            .as_bytes_with_nul(),
        b"ana\0"
    );
}

#[test]
fn a_name_says_what_is_wrong_with_it() {
    assert_eq!(InvalidName::Empty.to_string(), "the name is empty");
    assert_eq!(InvalidName::TooLong.to_string(), "the name is too long");
    assert_eq!(
        InvalidName::NotAllowed.to_string(),
        "the name has a character that is not allowed"
    );
}
