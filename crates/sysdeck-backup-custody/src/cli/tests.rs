#![allow(clippy::unwrap_used)]

use super::*;

fn read_line(list: &[&str]) -> (Result<Request, u8>, String, String) {
    let args: Vec<OsString> = list.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let request = read(&args, &mut out, &mut err);
    (
        request,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn each_verb_is_read() {
    for (word, verb) in [
        ("setup", Verb::Setup),
        ("seal", Verb::Seal),
        ("status", Verb::Status),
    ] {
        let request = read_line(&[word]).0.unwrap();
        assert_eq!(request.verb, verb, "{word}");
        assert!(request.given.is_empty());
    }
}

#[test]
fn the_verb_may_come_among_the_options_and_the_options_keep_their_order() {
    let request = read_line(&["--pin", "/p", "status", "--owner", "1:2", "--pin", "/q"])
        .0
        .unwrap();
    assert_eq!(request.verb, Verb::Status);
    assert_eq!(
        request.given,
        [("pin", "/p"), ("owner", "1:2"), ("pin", "/q")]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
    );
}

#[test]
fn every_option_of_the_table_is_given_with_its_value() {
    for opt in OPTIONS {
        let flag = format!("--{}", opt.long);
        let request = read_line(&["setup", flag.as_str(), "/v"]).0.unwrap();
        assert_eq!(
            request.given,
            [(opt.long.to_owned(), "/v".to_owned())],
            "{}",
            opt.long
        );
    }
    assert_eq!(OPTIONS.len(), 8);
}

#[test]
fn a_value_that_starts_with_a_dash_is_a_value() {
    let request = read_line(&["seal", "--from", "--pin"]).0.unwrap();
    assert_eq!(request.given, [("from".to_owned(), "--pin".to_owned())]);
}

#[test]
fn no_verb_an_unknown_one_or_a_second_one_ends_with_two() {
    for list in [
        &[][..],
        &["--pin", "/p"],
        &["start"],
        &["Setup"],
        &["setup", "seal"],
        &["setup", "setup"],
        &["status", "now"],
    ] {
        let (request, out, err) = read_line(list);
        assert_eq!(request.err(), Some(2), "{list:?}");
        assert!(out.is_empty());
        assert!(
            err.contains("give one of setup, seal or status")
                && err.contains("Try 'sysdeck-backup-custody --help'."),
            "{err}"
        );
    }
}

#[test]
fn a_verb_that_is_not_text_is_refused() {
    use std::os::unix::ffi::OsStringExt;
    let args = [OsString::from_vec(vec![0xff, 0xfe])];
    assert_eq!(read(&args, &mut Vec::new(), &mut Vec::new()).err(), Some(2));
}

#[test]
fn an_unknown_option_or_a_missing_value_ends_with_two() {
    for list in [&["setup", "--bogus"][..], &["setup", "--owner"]] {
        let (request, out, err) = read_line(list);
        assert_eq!(request.err(), Some(2), "{list:?}");
        assert!(out.is_empty());
        assert!(
            err.contains("Try 'sysdeck-backup-custody --help'."),
            "{err}"
        );
    }
}

#[test]
fn the_help_and_the_version_end_with_zero() {
    let (request, out, err) = read_line(&["-h"]);
    assert_eq!(request.err(), Some(0));
    assert!(out.contains("setup|seal|status [OPTIONS]") && out.contains("--systemd-creds PATH"));
    assert!(err.is_empty());
    let (request, out, _) = read_line(&["--version"]);
    assert_eq!(request.err(), Some(0));
    assert!(out.starts_with("sysdeck-backup-custody "), "{out}");
}
