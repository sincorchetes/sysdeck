use std::{ffi::OsString, os::unix::ffi::OsStringExt};

use super::*;
use crate::sample::{args, spec};

/// What `parse` said, with nothing borrowed.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Said {
    Help,
    Version,
    Run(Vec<(String, Option<String>)>, Vec<OsString>),
}

pub(super) fn said(rest: Rest, list: &[&str]) -> Result<Said, Fault> {
    said_os(rest, &args(list))
}

pub(super) fn said_os(rest: Rest, given: &[OsString]) -> Result<Said, Fault> {
    let spec = spec(rest);
    Ok(match parse(&spec, given)? {
        Outcome::Help => Said::Help,
        Outcome::Version => Said::Version,
        Outcome::Run(parsed) => {
            let options = parsed
                .given
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect();
            Said::Run(options, parsed.rest)
        }
    })
}

pub(super) fn run(options: &[(&str, Option<&str>)], rest: &[&str]) -> Result<Said, Fault> {
    Ok(Said::Run(
        options
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.map(str::to_owned)))
            .collect(),
        args(rest),
    ))
}

#[test]
fn no_arguments_are_nothing_given() {
    assert_eq!(said(Rest::Refuse, &[]), run(&[], &[]));
}

#[test]
fn a_flag_is_given_by_its_long_name_or_its_short_one() {
    assert_eq!(
        said(Rest::Refuse, &["--quiet"]),
        run(&[("quiet", None)], &[])
    );
    assert_eq!(said(Rest::Refuse, &["-q"]), run(&[("quiet", None)], &[]));
}

#[test]
fn short_flags_can_be_grouped() {
    assert_eq!(
        said(Rest::Refuse, &["-qa"]),
        run(&[("quiet", None), ("all", None)], &[])
    );
}

#[test]
fn a_value_comes_after_a_space_or_an_equal_sign() {
    let want = run(&[("panel", Some("wifi"))], &[]);
    assert_eq!(said(Rest::Refuse, &["--panel", "wifi"]), want);
    assert_eq!(said(Rest::Refuse, &["--panel=wifi"]), want);
    assert_eq!(said(Rest::Refuse, &["-p", "wifi"]), want);
    assert_eq!(said(Rest::Refuse, &["-pwifi"]), want);
    assert_eq!(said(Rest::Refuse, &["-p=wifi"]), want);
}

#[test]
fn a_short_option_with_a_value_ends_its_group() {
    let want = run(&[("quiet", None), ("panel", Some("wifi"))], &[]);
    assert_eq!(said(Rest::Refuse, &["-qp", "wifi"]), want);
    assert_eq!(said(Rest::Refuse, &["-qpwifi"]), want);
}

#[test]
fn a_long_option_without_a_short_name_takes_its_value() {
    assert_eq!(
        said(Rest::Refuse, &["--check-config", "wm.conf"]),
        run(&[("check-config", Some("wm.conf"))], &[])
    );
}

#[test]
fn an_empty_value_given_with_an_equal_sign_is_a_value() {
    assert_eq!(
        said(Rest::Refuse, &["--panel="]),
        run(&[("panel", Some(""))], &[])
    );
}

#[test]
fn what_follows_a_valued_option_is_its_value_even_if_it_looks_like_an_option() {
    assert_eq!(
        said(Rest::Refuse, &["--panel", "-h"]),
        run(&[("panel", Some("-h"))], &[])
    );
}

#[test]
fn the_options_come_in_the_order_they_were_given() {
    let want = run(&[("all", None), ("quiet", None), ("all", None)], &[]);
    assert_eq!(said(Rest::Refuse, &["-a", "-q", "--all"]), want);
}

#[test]
fn help_and_version_are_asked_for_in_either_form() {
    for (list, want) in [
        (&["-h"][..], Said::Help),
        (&["--help"], Said::Help),
        (&["-V"], Said::Version),
        (&["--version"], Said::Version),
        (&["-qh"], Said::Help),
        (&["-aV"], Said::Version),
    ] {
        assert_eq!(said(Rest::Refuse, list), Ok(want), "{list:?}");
    }
}

#[test]
fn the_reading_ends_at_help_so_what_comes_after_is_not_checked() {
    assert_eq!(said(Rest::Refuse, &["-h", "--nonsense"]), Ok(Said::Help));
    assert_eq!(
        said(Rest::Refuse, &["--nonsense", "-h"]),
        Err(Fault::Unknown("--nonsense".into()))
    );
}

#[test]
fn help_and_version_take_no_value() {
    assert_eq!(
        said(Rest::Refuse, &["--help=x"]),
        Err(Fault::TakesNoValue("--help=x".into()))
    );
    assert_eq!(
        said(Rest::Refuse, &["--version=1"]),
        Err(Fault::TakesNoValue("--version=1".into()))
    );
}

#[test]
fn what_is_unknown_is_said_as_it_was_typed() {
    assert_eq!(
        said(Rest::Refuse, &["--nope"]),
        Err(Fault::Unknown("--nope".into()))
    );
    assert_eq!(
        said(Rest::Refuse, &["--nope=1"]),
        Err(Fault::Unknown("--nope=1".into()))
    );
    assert_eq!(
        said(Rest::Refuse, &["-z"]),
        Err(Fault::Unknown("-z".into()))
    );
    assert_eq!(
        said(Rest::Refuse, &["-qz"]),
        Err(Fault::Unknown("-z".into()))
    );
    assert_eq!(
        said(Rest::Refuse, &["-é"]),
        Err(Fault::Unknown("-é".into()))
    );
}

#[test]
fn a_valued_option_with_nothing_after_it_is_missing_its_value() {
    assert_eq!(
        said(Rest::Refuse, &["--panel"]),
        Err(Fault::MissingValue("--panel".into()))
    );
    assert_eq!(
        said(Rest::Refuse, &["-p"]),
        Err(Fault::MissingValue("-p".into()))
    );
    assert_eq!(
        said(Rest::Refuse, &["-qp"]),
        Err(Fault::MissingValue("-qp".into()))
    );
}

#[test]
fn a_flag_given_a_value_is_refused() {
    assert_eq!(
        said(Rest::Refuse, &["--quiet=1"]),
        Err(Fault::TakesNoValue("--quiet=1".into()))
    );
}

#[test]
fn a_value_that_is_not_text_is_refused() {
    let bad = OsString::from_vec(vec![0x66, 0xff]);
    let given = vec![OsString::from("--panel"), bad];
    assert_eq!(
        said_os(Rest::Refuse, &given),
        Err(Fault::NotText("f\u{fffd}".into()))
    );
}

#[test]
fn what_was_given_can_be_asked_for() {
    let spec = spec(Rest::Refuse);
    let given = args(&["-q", "--panel", "a", "--panel=b"]);
    let Ok(Outcome::Run(parsed)) = parse(&spec, &given) else {
        assert_eq!(said(Rest::Refuse, &["-q"]), Ok(Said::Help));
        return;
    };
    assert!(parsed.has("quiet"));
    assert!(!parsed.has("all"));
    assert_eq!(parsed.value("panel"), Some("b"));
    assert_eq!(parsed.value("quiet"), None);
    assert_eq!(parsed.value("all"), None);
}
