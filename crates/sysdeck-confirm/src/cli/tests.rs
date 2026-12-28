#![allow(clippy::unwrap_used)]

use std::os::unix::ffi::OsStringExt;

use super::*;

fn run_os(args: &[OsString]) -> (Result<Asked, u8>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(args, &mut out, &mut err);
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn run_with(list: &[&str]) -> (Result<Asked, u8>, String, String) {
    let args: Vec<OsString> = list.iter().map(OsString::from).collect();
    run_os(&args)
}

#[test]
fn each_word_of_the_list_is_what_it_names() {
    assert_eq!(run_with(&["record-screen"]).0, Ok(Asked::Screen));
    assert_eq!(run_with(&["record-window"]).0, Ok(Asked::Window));
    assert_eq!(run_with(&["record-area"]).0, Ok(Asked::Area));
}

#[test]
fn a_word_that_is_not_on_the_list_is_refused_with_two_and_said() {
    for wrong in [
        "record",
        "Record-Screen",
        "record-screen ",
        "record-screen=DP-1",
        "screen",
        "",
    ] {
        let (result, out, err) = run_with(&[wrong]);
        assert_eq!((result, out.as_str()), (Err(2), ""), "{wrong:?}");
        assert!(
            err.starts_with(&format!("sysdeck-confirm: unexpected argument: {wrong}\n")),
            "{err}"
        );
        assert!(err.ends_with("Try 'sysdeck-confirm --help'.\n"), "{err}");
    }
}

#[test]
fn no_word_is_refused_and_the_list_is_said() {
    let (result, out, err) = run_with(&[]);
    assert_eq!((result, out.as_str()), (Err(2), ""));
    assert!(
        err.starts_with(
            "sysdeck-confirm: needs a value: record-screen | record-window | record-area\n"
        ),
        "{err}"
    );
}

#[test]
fn nothing_is_taken_after_the_word_and_what_was_too_much_is_said() {
    // Not the name of a screen, and not a second word of the list.
    for (wrong, extra) in [
        (&["record-screen", "DP-1"][..], "DP-1"),
        (&["record-screen", "record-window"], "record-window"),
        (&["bogus", "record-area", "x"], "record-area"),
    ] {
        let (result, out, err) = run_with(wrong);
        assert_eq!((result, out.as_str()), (Err(2), ""), "{wrong:?}");
        assert!(
            err.starts_with(&format!("sysdeck-confirm: unexpected argument: {extra}\n")),
            "{err}"
        );
    }
}

#[test]
fn an_option_is_unknown_and_a_word_that_is_not_text_is_not_on_the_list() {
    let (result, _, err) = run_with(&["--output", "DP-1"]);
    assert_eq!(result, Err(2));
    assert!(err.contains("unknown option"), "{err}");
    let not_text = OsString::from_vec(vec![b'r', 0xff]);
    assert_eq!(run_os(&[not_text]).0, Err(2));
}

#[test]
fn the_help_and_the_version_end_with_zero_on_stdout() {
    let (result, out, err) = run_with(&["--help"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(
        out.contains("sysdeck-confirm record-screen | record-window | record-area"),
        "{out}"
    );
    let (result, out, _) = run_with(&["-V"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-confirm "), "{out}");
}
