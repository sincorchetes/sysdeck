use std::{ffi::OsString, os::unix::ffi::OsStringExt};

use super::tests::{Said, run, said, said_os};
use super::*;

#[test]
fn what_is_not_an_option_is_an_error_when_the_program_takes_none() {
    assert_eq!(
        said(Rest::Refuse, &["file"]),
        Err(Fault::Unexpected("file".into()))
    );
    assert_eq!(
        said(Rest::Refuse, &["-"]),
        Err(Fault::Unexpected("-".into()))
    );
}

#[test]
fn what_is_not_an_option_is_collected_among_the_options() {
    assert_eq!(
        said(Rest::Collect, &["one", "-q", "-", "two"]),
        run(&[("quiet", None)], &["one", "-", "two"])
    );
}

#[test]
fn a_path_that_is_not_text_is_collected_as_it_is() {
    let path = OsString::from_vec(vec![0x66, 0xff]);
    assert_eq!(
        said_os(Rest::Collect, std::slice::from_ref(&path)),
        Ok(Said::Run(vec![], vec![path]))
    );
}

#[test]
fn two_dashes_end_the_options() {
    assert_eq!(
        said(Rest::Collect, &["--", "--quiet", "-h"]),
        run(&[], &["--quiet", "-h"])
    );
    assert_eq!(
        said(Rest::Collect, &["-q", "--", "--"]),
        run(&[("quiet", None)], &["--"])
    );
    assert_eq!(
        said(Rest::Refuse, &["--", "file"]),
        Err(Fault::Unexpected("file".into()))
    );
}

#[test]
fn a_program_to_run_stops_the_options_and_keeps_what_follows_untouched() {
    assert_eq!(
        said(Rest::Verbatim, &["-q", "prog", "--quiet", "-h", "--", "x"]),
        run(&[("quiet", None)], &["prog", "--quiet", "-h", "--", "x"])
    );
}

#[test]
fn help_before_the_program_is_for_us_and_after_it_is_the_programs() {
    assert_eq!(said(Rest::Verbatim, &["-h", "prog"]), Ok(Said::Help));
    assert_eq!(
        said(Rest::Verbatim, &["prog", "-h"]),
        run(&[], &["prog", "-h"])
    );
}

#[test]
fn a_program_to_run_can_be_given_after_two_dashes() {
    assert_eq!(
        said(Rest::Verbatim, &["--", "-q", "x"]),
        run(&[], &["-q", "x"])
    );
}

#[test]
fn up_to_the_most_arguments_are_read_and_one_more_is_refused() {
    let many = vec!["-q"; MOST_ARGUMENTS];
    assert!(said(Rest::Refuse, &many).is_ok());
    let too_many = vec!["-q"; MOST_ARGUMENTS + 1];
    assert_eq!(said(Rest::Refuse, &too_many), Err(Fault::TooMany));
}

#[test]
fn an_argument_up_to_the_longest_is_read_and_a_longer_one_is_refused() {
    let longest = "x".repeat(LONGEST_ARGUMENT);
    assert!(said(Rest::Collect, &[&longest]).is_ok());
    let longer = "x".repeat(LONGEST_ARGUMENT + 1);
    assert_eq!(said(Rest::Collect, &[&longer]), Err(Fault::TooLong));
}

#[test]
fn the_size_is_checked_before_help_is_looked_for() {
    let longer = "x".repeat(LONGEST_ARGUMENT + 1);
    assert_eq!(said(Rest::Collect, &["-h", &longer]), Err(Fault::TooLong));
}
