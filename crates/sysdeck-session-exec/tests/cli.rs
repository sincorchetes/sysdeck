//! `sysdeck-session-exec -h`, `--version` and the options it refuses, as a program. They end before
//! a byte of the input is read and before anything runs as anyone; what follows the user is the
//! program's, even `-h`. Nothing here runs as root.

#![allow(clippy::unwrap_used)]

use std::process::{Command, Stdio};

fn exec(arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck-session-exec"))
        .args(arguments)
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
    let (code, out, err) = exec(&["--help"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(
        out.contains("--keep-input") && out.contains("USER PROGRAM"),
        "{out}"
    );
}

#[test]
fn the_version_is_one_line() {
    let (code, out, err) = exec(&["-V"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn an_option_that_is_not_ours_exits_two_before_anything_else() {
    for arguments in [&["--bogus"][..], &["--keep-input", "-x"]] {
        let (code, out, err) = exec(arguments);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{arguments:?}");
        assert!(
            err.ends_with("Try 'sysdeck-session-exec --help'.\n"),
            "{err}"
        );
    }
}

#[test]
fn help_after_the_user_is_the_programs_and_the_request_is_refused_as_before() {
    // With the input closed the environment is empty, so the request is well formed and it is the
    // root check that stops it (this runs as a user): never the help.
    let (code, out, err) = exec(&["ana", "true", "--help"]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.starts_with("sysdeck-session-exec: "), "{err}");
    assert!(!err.contains("Try '"), "{err}");
}
