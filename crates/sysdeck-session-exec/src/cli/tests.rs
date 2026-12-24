#![allow(clippy::unwrap_used)]

use super::*;

fn run_with(list: &[&str]) -> (Result<Invocation, u8>, String, String) {
    let args: Vec<OsString> = list.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(&args, &mut out, &mut err);
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn invocation(keep_input: bool, list: &[&str]) -> Invocation {
    Invocation {
        keep_input,
        arguments: list.iter().map(OsString::from).collect(),
    }
}

#[test]
fn the_user_the_program_and_its_arguments_come_through_untouched() {
    assert_eq!(
        run_with(&["ana", "/bin/true", "x", "y"]).0,
        Ok(invocation(false, &["ana", "/bin/true", "x", "y"]))
    );
}

#[test]
fn keep_input_is_taken_only_before_the_user() {
    assert_eq!(
        run_with(&["--keep-input", "ana", "/bin/true"]).0,
        Ok(invocation(true, &["ana", "/bin/true"]))
    );
    // After the user it is an argument of the program, not ours.
    assert_eq!(
        run_with(&["ana", "/bin/true", "--keep-input"]).0,
        Ok(invocation(false, &["ana", "/bin/true", "--keep-input"]))
    );
    assert_eq!(
        run_with(&["ana", "--keep-input", "/bin/true"]).0,
        Ok(invocation(false, &["ana", "--keep-input", "/bin/true"]))
    );
}

#[test]
fn what_follows_the_user_is_never_help_or_version_or_an_option() {
    for word in ["-h", "--help", "-V", "--version", "--bogus", "--"] {
        assert_eq!(
            run_with(&["ana", "/bin/true", word]).0,
            Ok(invocation(false, &["ana", "/bin/true", word])),
            "{word}"
        );
    }
}

#[test]
fn the_two_dashes_end_the_options_and_are_not_the_user() {
    assert_eq!(
        run_with(&["--keep-input", "--", "ana", "/bin/true"]).0,
        Ok(invocation(true, &["ana", "/bin/true"]))
    );
}

#[test]
fn no_arguments_is_for_the_request_to_refuse_not_this_table() {
    assert_eq!(run_with(&[]).0, Ok(invocation(false, &[])));
}

#[test]
fn the_help_and_the_version_end_with_zero_on_stdout() {
    let (result, out, err) = run_with(&["--help"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(
        out.contains("[--keep-input] USER PROGRAM [ARGUMENT]..."),
        "{out}"
    );
    let (result, out, _) = run_with(&["-V"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-session-exec "), "{out}");
}

#[test]
fn an_option_before_the_user_that_is_not_ours_is_refused_with_two() {
    for wrong in [&["--bogus", "ana", "x"][..], &["-x"], &["--keep-input=1"]] {
        let (result, out, err) = run_with(wrong);
        assert_eq!((result, out.as_str()), (Err(2), ""), "{wrong:?}");
        assert!(
            err.ends_with("Try 'sysdeck-session-exec --help'.\n"),
            "{err}"
        );
    }
}
