//! `sysdeck-entry-worker -h`, `--version` and the options it refuses, as a program: the code and the
//! text, with the input closed, before anything is hardened or read from the greeter. A wrong seat
//! is not this file's: `program.rs` has it.

#![allow(clippy::unwrap_used)]

use std::process::{Command, Stdio};

fn worker(arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck-entry-worker"))
        .args(arguments)
        .env_clear()
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn the_help_goes_to_stdout_and_exits_zero() {
    let (code, out, err) = worker(&["--help"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.contains("SEAT VT"), "{out}");
}

#[test]
fn the_version_is_one_line() {
    let (code, out, err) = worker(&["-V"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn an_option_it_does_not_have_exits_two_on_stderr() {
    for arguments in [&["--bogus"][..], &["seat0", "-x"]] {
        let (code, out, err) = worker(arguments);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{arguments:?}");
        assert!(
            err.ends_with("Try 'sysdeck-entry-worker --help'.\n"),
            "{err}"
        );
    }
}

#[test]
fn a_seat_that_is_not_one_still_ends_with_one_and_the_usage_line() {
    let (code, out, err) = worker(&["tty0", "1"]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.contains("usage: sysdeck-entry-worker SEAT VT"), "{err}");
}
