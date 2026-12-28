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
fn a_user_name_may_be_that_of_a_directory_service() {
    for good in [
        "ana",
        "ana.garcia",
        "jos\u{e9}",
        "DOMAIN\\ana",
        "ana@example.org",
        "...",
        "ana..garcia",
    ] {
        assert_eq!(UserName::new(good).unwrap().as_str(), good);
    }
}

#[test]
fn a_user_name_with_a_control_character_is_refused() {
    for bad in ["a\0b", "a\nb", "a\u{1b}[2Jb", "\t", "a\u{7f}", "a\u{85}b"] {
        assert_eq!(UserName::new(bad), Err(InvalidName::NotAllowed), "{bad:?}");
    }
    for bad in [".", "..", "../ana", "a/b", "/", "ana:x:0", ":"] {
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
        Service::new("login")
            .unwrap()
            .to_c_string()
            .unwrap()
            .as_bytes(),
        b"login"
    );
    assert_eq!(
        UserName::new("ana")
            .unwrap()
            .to_c_string()
            .unwrap()
            .as_bytes_with_nul(),
        b"ana\0"
    );
}

#[test]
fn an_environment_name_is_a_plain_identifier() {
    for good in ["XDG_SEAT", "_x", "a1", "A"] {
        assert_eq!(EnvName::new(good).unwrap().as_str(), good);
    }
    for bad in [
        "1A",
        "A=B",
        "A B",
        "A-B",
        "",
        "caf\u{e9}",
        "A\0",
        "a.b",
        "$HOME",
    ] {
        assert!(EnvName::new(bad).is_err(), "{bad:?}");
    }
    assert!(EnvName::new(&"N".repeat(MAX_ENV_NAME)).is_ok());
    assert_eq!(
        EnvName::new(&"N".repeat(MAX_ENV_NAME + 1)),
        Err(InvalidName::TooLong)
    );
}

#[test]
fn an_environment_value_may_be_empty_and_has_no_control_characters() {
    for good in ["", "seat0", "a b", "caf\u{e9}", "a=b", "/run/user/1000"] {
        assert_eq!(EnvValue::new(good).unwrap().as_str(), good);
    }
    for bad in ["a\0b", "a\nb", "\u{1b}[2J", "a\u{7f}"] {
        assert_eq!(EnvValue::new(bad), Err(InvalidName::NotAllowed), "{bad:?}");
    }
    assert!(EnvValue::new(&"v".repeat(MAX_ENV_VALUE)).is_ok());
    assert_eq!(
        EnvValue::new(&"v".repeat(MAX_ENV_VALUE + 1)),
        Err(InvalidName::TooLong)
    );
}

#[test]
fn a_terminal_name_is_a_path_of_plain_characters() {
    for good in ["tty3", "/dev/tty3", "pts/0", "a.b_c-1"] {
        assert_eq!(TtyName::new(good).unwrap().as_str(), good);
    }
    for bad in ["", "tty 3", "tty;3", "tty\n", "t\0y", "caf\u{e9}"] {
        assert!(TtyName::new(bad).is_err(), "{bad:?}");
    }
    for escaping in ["..", "../../etc/shadow", "/dev/../etc/shadow"] {
        assert_eq!(TtyName::new(escaping), Err(InvalidName::NotAllowed));
    }
    assert_eq!(
        TtyName::new(&"t".repeat(MAX_TTY + 1)),
        Err(InvalidName::TooLong)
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
