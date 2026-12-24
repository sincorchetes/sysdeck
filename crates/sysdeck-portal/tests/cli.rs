//! `xdg-desktop-portal-sysdeck -h`, `--version` and the arguments it refuses, as a program: the
//! code and the text, with no compositor and no bus.

#![allow(clippy::unwrap_used)]

use std::process::Command;

fn portal(arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_xdg-desktop-portal-sysdeck"))
        .args(arguments)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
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
    let (code, out, err) = portal(&["--help"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.contains("--try-capture FILE"), "{out}");
}

#[test]
fn the_version_is_one_line() {
    let (code, out, err) = portal(&["-V"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn a_wrong_argument_exits_two_on_stderr() {
    for arguments in [&["--bogus"][..], &["--try-capture"], &["x"]] {
        let (code, out, err) = portal(arguments);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{arguments:?}");
        assert!(
            err.ends_with("Try 'xdg-desktop-portal-sysdeck --help'.\n"),
            "{err}"
        );
    }
}

#[test]
fn try_capture_with_no_compositor_fails_with_one_not_two() {
    let (code, _, err) = portal(&["--try-capture", "/nonexistent/x.ppm"]);
    assert_eq!(code, Some(1), "{err}");
    assert!(!err.contains("Try '"), "{err}");
}
