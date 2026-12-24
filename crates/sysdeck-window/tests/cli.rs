//! `sysdeck-window -h`, `--version` and the arguments it refuses, as a program. None of them opens a
//! window, so they run with no display.

#![allow(clippy::unwrap_used)]

use std::process::Command;

fn window(arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck-window"))
        .args(arguments)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn the_help_lists_the_options_and_exits_zero() {
    let (code, out, err) = window(&["--help"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    for option in ["--terminal", "--apps", "--power", "--greeter", "--panel"] {
        assert!(out.contains(option), "{option}: {out}");
    }
}

#[test]
fn the_version_is_one_line() {
    let (code, out, err) = window(&["-V"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.starts_with("sysdeck-window "), "{out}");
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn a_wrong_argument_exits_two_before_any_window_is_asked_for() {
    for arguments in [
        &["--other"][..],
        &["--panel", "nowhere"],
        &["--apps", "--power"],
    ] {
        let (code, out, err) = window(arguments);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{arguments:?}");
        assert!(err.ends_with("Try 'sysdeck-window --help'.\n"), "{err}");
    }
}
