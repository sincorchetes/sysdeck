//! `sysdeck-record -h`, `--version` and the arguments it refuses, as a program. None of them
//! connects to a compositor, so they run with no session.

#![allow(clippy::unwrap_used)]

use std::process::Command;

fn record(arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck-record"))
        .args(arguments)
        .env("LC_ALL", "en_US.UTF-8")
        .env_remove("WAYLAND_DISPLAY")
        // No session bus: a wrong command line also tries to notify, and a test must not pop up
        // a notice on the desktop of whoever runs it.
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env("XDG_RUNTIME_DIR", "/nonexistent")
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
    let (code, out, err) = record(&["--help"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.contains("--sound mic|desktop|both"), "{out}");
}

#[test]
fn the_version_is_one_line() {
    let (code, out, err) = record(&["-V"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn a_wrong_command_line_exits_two_on_stderr_before_any_connection() {
    let (code, out, err) = record(&["--sound", "loud"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.starts_with("sysdeck-record: --sound needs"), "{err}");
    // The notice that was tried, with no bus to carry it, comes after.
    assert!(err.contains("Try 'sysdeck-record --help'.\n"), "{err}");
}
