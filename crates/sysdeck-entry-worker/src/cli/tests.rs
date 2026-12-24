#![allow(clippy::unwrap_used)]

use std::os::unix::ffi::OsStringExt;

use super::*;

fn run_with(args: &[OsString]) -> (Result<Vec<String>, u8>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(args, &mut out, &mut err);
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn texts(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

#[test]
fn the_seat_and_the_vt_come_through_as_they_are() {
    let (result, out, err) = run_with(&texts(&["seat0", "1"]));
    assert_eq!(result, Ok(vec!["seat0".to_owned(), "1".to_owned()]));
    assert_eq!((out.as_str(), err.as_str()), ("", ""));
}

#[test]
fn what_is_not_a_seat_or_a_vt_is_left_to_the_seat_to_refuse() {
    // Not this module's to decide: the words are the same as given, however many.
    assert_eq!(run_with(&texts(&[])).0, Ok(vec![]));
    assert_eq!(
        run_with(&texts(&["a", "b", "c"])).0,
        Ok(vec!["a".to_owned(), "b".to_owned(), "c".to_owned()])
    );
}

#[test]
fn the_help_and_the_version_end_with_zero_on_stdout() {
    let (result, out, err) = run_with(&texts(&["--help"]));
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(out.contains("SEAT VT"), "{out}");
    let (result, out, _) = run_with(&texts(&["-V"]));
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-entry-worker "), "{out}");
}

#[test]
fn an_option_or_an_argument_that_is_not_text_is_refused_with_two() {
    for wrong in [texts(&["--bogus"]), texts(&["seat0", "--x"])] {
        let (result, out, err) = run_with(&wrong);
        assert_eq!((result, out.as_str()), (Err(2), ""), "{wrong:?}");
        assert!(err.contains("unknown option"), "{err}");
        assert!(
            err.ends_with("Try 'sysdeck-entry-worker --help'.\n"),
            "{err}"
        );
    }
    let (result, out, err) = run_with(&[OsString::from_vec(vec![0xff, 0xfe])]);
    assert_eq!((result, out.as_str()), (Err(2), ""));
    assert!(
        err.ends_with("Try 'sysdeck-entry-worker --help'.\n"),
        "{err}"
    );
}
