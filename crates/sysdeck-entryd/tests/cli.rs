//! `sysdeck-entryd -h`, `--version` and the arguments it refuses, as a program: the code and the
//! text, before the socket is bound or a greeter started. It never runs as root here.

#![allow(clippy::unwrap_used)]

use std::process::Command;

fn entryd(arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck-entryd"))
        .args(arguments)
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
    let (code, out, err) = entryd(&["--help"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.contains("[VT]"), "{out}");
}

#[test]
fn the_version_is_one_line() {
    let (code, out, err) = entryd(&["-V"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn a_wrong_argument_exits_two_on_stderr() {
    for arguments in [&["tty1"][..], &["1", "2"], &["--bogus"]] {
        let (code, out, err) = entryd(arguments);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{arguments:?}");
        assert!(err.ends_with("Try 'sysdeck-entryd --help'.\n"), "{err}");
    }
}
