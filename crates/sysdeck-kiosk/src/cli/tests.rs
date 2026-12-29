use super::*;

fn read_args(args: &[&str]) -> (Result<Bench, u8>, String, String) {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(&args, &mut out, &mut err);
    (
        result,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn no_arguments_are_the_defaults() {
    let (result, _, _) = read_args(&[]);
    assert_eq!(
        result,
        Ok(Bench {
            card: PathBuf::from("/dev/dri/card0"),
            scenario: Scenario::Cursor,
            limit: Duration::from_secs(10),
            keep_mapping: false,
            through_seat: false,
            keys: false,
            serve: false,
            client: Vec::new(),
        })
    );
}

#[test]
fn the_options_are_read() {
    let (result, _, _) = read_args(&[
        "--card",
        "/dev/dri/card1",
        "--scenario",
        "full",
        "--seconds",
        "3",
        "--keep-mapping",
        "--through-seat",
    ]);
    assert_eq!(
        result,
        Ok(Bench {
            card: PathBuf::from("/dev/dri/card1"),
            scenario: Scenario::Full,
            limit: Duration::from_secs(3),
            keep_mapping: true,
            through_seat: true,
            keys: false,
            serve: false,
            client: Vec::new(),
        })
    );
}

#[test]
fn a_wrong_scenario_or_seconds_is_refused_with_a_reason() {
    for args in [
        &["--scenario", "x"][..],
        &["--seconds", "x"],
        &["--seconds", "0"],
        &["--seconds", "601"],
    ] {
        let (result, _, err) = read_args(args);
        assert_eq!(result, Err(USAGE));
        assert!(err.starts_with("sysdeck-kiosk: the "), "{err}");
    }
    assert!(read_args(&["--seconds", "600"]).0.is_ok());
}

#[test]
fn help_and_version_end_with_ok_and_say_something() {
    let (result, out, _) = read_args(&["-h"]);
    assert_eq!(result, Err(0));
    assert!(out.contains("--scenario"));
    let (result, out, _) = read_args(&["--version"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-kiosk"));
}

#[test]
fn something_that_is_not_an_option_is_refused() {
    assert_eq!(read_args(&["/dev/dri/card0"]).0, Err(USAGE));
}

#[test]
fn the_card_is_opened_as_a_file_unless_the_seat_is_asked() {
    let (seat, _, _) = read_args(&["--through-seat"]);
    let seat = seat.unwrap();
    assert!(seat.through_seat && !seat.keep_mapping);
    let (mapping, _, _) = read_args(&["--keep-mapping"]);
    let mapping = mapping.unwrap();
    assert!(mapping.keep_mapping && !mapping.through_seat);
}

#[test]
fn the_keys_are_asked_for_alone_and_for_as_long_as_the_seconds_say() {
    let (keys, _, _) = read_args(&["--keys", "--seconds", "2"]);
    let keys = keys.unwrap();
    assert!(keys.keys && !keys.through_seat && !keys.keep_mapping);
    assert_eq!(keys.limit, Duration::from_secs(2));
    let (none, _, _) = read_args(&[]);
    assert!(!none.unwrap().keys);
}

#[test]
fn the_login_screen_is_the_program_that_follows_the_dashes_with_its_arguments_as_they_came() {
    let (serve, _, _) = read_args(&[
        "--serve",
        "--card",
        "/dev/dri/card1",
        "--",
        "sysdeck-softwindow",
        "--greeter",
        "-x",
    ]);
    let serve = serve.unwrap();
    assert!(serve.serve && !serve.keys);
    assert_eq!(serve.card, PathBuf::from("/dev/dri/card1"));
    let words: Vec<_> = ["sysdeck-softwindow", "--greeter", "-x"]
        .into_iter()
        .map(OsString::from)
        .collect();
    assert_eq!(serve.client, words);
}

#[test]
fn a_program_with_no_serve_or_serve_with_no_program_is_refused_with_the_reason() {
    let (result, _, err) = read_args(&["--serve"]);
    assert_eq!(result, Err(USAGE));
    assert!(err.contains("needs the program"), "{err}");
    let (result, _, err) = read_args(&["--", "greeter"]);
    assert_eq!(result, Err(USAGE));
    assert!(err.contains("unexpected argument 'greeter'"), "{err}");
    let (result, _, err) = read_args(&["--serve", "--keys", "--", "greeter"]);
    assert_eq!(result, Err(USAGE));
    assert!(err.contains("two different runs"), "{err}");
}
