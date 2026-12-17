use super::*;

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

fn parse(list: &[&str], environment: &[u8]) -> Result<Request, Error> {
    Request::parse(args(list), environment)
}

fn why(error: Error) -> &'static str {
    match error {
        Error::Usage(why) | Error::Environment(why) => why,
        other => panic!("not a request error: {other}"),
    }
}

#[test]
fn a_request_is_a_user_a_program_its_arguments_and_an_environment() {
    let request = parse(&["ana", "niri-session", "--x", "y"], b"A=1\0B=two\0").unwrap();

    assert_eq!(request.user, "ana");
    assert_eq!(request.program, "niri-session");
    assert_eq!(request.args, ["--x", "y"]);
    assert_eq!(
        request.env,
        [
            ("A".to_owned(), b"1".to_vec()),
            ("B".to_owned(), b"two".to_vec())
        ]
    );
}

#[test]
fn a_user_and_a_program_are_needed() {
    assert_eq!(why(parse(&[], b"").unwrap_err()), "no user");
    assert_eq!(why(parse(&["ana"], b"").unwrap_err()), "no program");
    assert!(parse(&["ana", ""], b"").is_err());
}

#[test]
fn a_user_name_has_its_limits() {
    for bad in ["", "a\nb", "a\u{1b}b"] {
        assert!(parse(&[bad, "x"], b"").is_err(), "{bad:?}");
    }
    let longest = "u".repeat(MAX_USER);
    let too_long = "u".repeat(MAX_USER + 1);
    assert!(parse(&[longest.as_str(), "x"], b"").is_ok());
    assert!(parse(&[too_long.as_str(), "x"], b"").is_err());
}

#[test]
fn the_arguments_are_bounded() {
    let many: Vec<String> = (0..MAX_ARGS).map(|i| i.to_string()).collect();
    let mut list = vec!["ana", "x"];
    list.extend(many.iter().map(String::as_str));
    assert!(parse(&list, b"").is_ok());
    list.push("one more");
    assert!(parse(&list, b"").is_err());

    let longest = "a".repeat(MAX_ARG);
    let too_long = "a".repeat(MAX_ARG + 1);
    assert!(parse(&["ana", "x", longest.as_str()], b"").is_ok());
    assert!(parse(&["ana", "x", too_long.as_str()], b"").is_err());
    assert!(parse(&["ana", longest.as_str()], b"").is_ok());
    assert!(parse(&["ana", too_long.as_str()], b"").is_err());
}

#[test]
fn the_most_environment_is_every_entry_at_its_longest_with_its_nul() {
    assert_eq!(MAX_ENV_BYTES, 256 * 4097);
}

#[test]
fn no_environment_is_an_empty_one() {
    assert!(parse(&["ana", "x"], b"").unwrap().env.is_empty());
}

#[test]
fn a_value_is_bytes_and_may_hold_an_equals_sign_or_be_empty() {
    let request = parse(&["ana", "x"], b"A=x=y\0B=\xFF\xFE\0C=\0").unwrap();

    assert_eq!(
        request.env,
        [
            ("A".to_owned(), b"x=y".to_vec()),
            ("B".to_owned(), vec![0xFF, 0xFE]),
            ("C".to_owned(), vec![]),
        ]
    );
}

#[test]
fn a_name_given_twice_keeps_the_last_value() {
    let request = parse(&["ana", "x"], b"A=1\0B=2\0A=3\0").unwrap();

    assert_eq!(
        request.env,
        [
            ("B".to_owned(), b"2".to_vec()),
            ("A".to_owned(), b"3".to_vec())
        ]
    );
}

#[test]
fn an_environment_that_is_not_well_formed_is_an_error_and_not_a_guess() {
    let bad = |environment: &[u8]| parse(&["ana", "x"], environment).unwrap_err();

    assert_eq!(why(bad(b"A=1")), "the last entry does not end with a NUL");
    assert_eq!(why(bad(b"A=1\0\0")), "an entry has no =");
    assert_eq!(why(bad(b"NOEQUALS\0")), "an entry has no =");
    for name in ["1A=x", "A B=x", "A-B=x", "=x", "caf\u{e9}=x"] {
        let mut entry = name.as_bytes().to_vec();
        entry.push(0);
        assert_eq!(
            why(bad(&entry)),
            "a name is not a plain identifier",
            "{name}"
        );
    }
}

#[test]
fn the_environment_is_bounded() {
    // `NAME=` and then enough `v` for the entry to be `length` bytes, ended by a NUL.
    let entry = |name_and_equals: &str, length: usize| {
        let mut bytes = name_and_equals.as_bytes().to_vec();
        bytes.resize(length, b'v');
        bytes.push(0);
        bytes
    };
    assert!(parse(&["ana", "x"], &entry("A=", MAX_ENV_ENTRY)).is_ok());
    assert_eq!(
        why(parse(&["ana", "x"], &entry("A=", MAX_ENV_ENTRY + 1)).unwrap_err()),
        "an entry is too long"
    );

    let many = |n: usize| -> Vec<u8> {
        (0..n)
            .flat_map(|i| format!("V{i}=x\0").into_bytes())
            .collect()
    };
    assert_eq!(
        parse(&["ana", "x"], &many(MAX_ENV_ENTRIES))
            .unwrap()
            .env
            .len(),
        MAX_ENV_ENTRIES
    );
    assert_eq!(
        why(parse(&["ana", "x"], &many(MAX_ENV_ENTRIES + 1)).unwrap_err()),
        "too many entries"
    );
    let name_too_long = format!("{}=", "N".repeat(MAX_ENV_NAME + 1));
    assert_eq!(
        why(parse(&["ana", "x"], &entry(&name_too_long, 100)).unwrap_err()),
        "a name is not a plain identifier"
    );
    let longest_name = format!("{}=", "N".repeat(MAX_ENV_NAME));
    assert!(parse(&["ana", "x"], &entry(&longest_name, 100)).is_ok());
}

#[test]
fn a_user_whose_name_starts_with_a_dash_is_refused_so_that_no_flag_is_a_user() {
    for user in ["-x", "--keep-input", "-"] {
        let arguments = [OsString::from(user), OsString::from("session")];
        assert!(
            matches!(Request::parse(arguments, b""), Err(Error::Usage(_))),
            "{user}"
        );
    }
    let arguments = [OsString::from("ana-b"), OsString::from("session")];
    assert!(Request::parse(arguments, b"").is_ok());
}

#[test]
fn the_input_is_the_programs_only_if_it_was_asked() {
    let arguments = [OsString::from("ana"), OsString::from("session")];
    assert!(!Request::parse(arguments, b"").unwrap().keep_input);
}
