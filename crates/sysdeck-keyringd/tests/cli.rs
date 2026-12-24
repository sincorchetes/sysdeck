//! `sysdeck-keyringd -h`, `--version` and the arguments it refuses, as a program: the code and the
//! text, before the vault or a bus is touched.

#![allow(clippy::unwrap_used)]

use std::process::Command;

fn keyringd(arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck-keyringd"))
        .args(arguments)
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
    let (code, out, err) = keyringd(&["--help"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.contains("[lock]"), "{out}");
}

#[test]
fn the_version_is_one_line() {
    let (code, out, err) = keyringd(&["-V"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn a_wrong_argument_exits_two_on_stderr() {
    for arguments in [&["unlock"][..], &["lock", "x"], &["--bogus"]] {
        let (code, out, err) = keyringd(arguments);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{arguments:?}");
        assert!(err.ends_with("Try 'sysdeck-keyringd --help'.\n"), "{err}");
    }
}

#[test]
fn lock_with_no_service_and_no_bus_fails_with_one_not_two() {
    let (code, out, err) = keyringd(&["lock"]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(!err.contains("Try '"), "{err}");
}
