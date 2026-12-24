//! `sysdeck-owners-probe` as a service or a unit starts it: the command line is read before
//! anything is done with the input.

#![allow(clippy::unwrap_used)]

use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-owners-probe");

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(BIN)
        .args(args)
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
fn the_version_and_the_help_are_answered_with_zero() {
    for flag in ["--version", "-h"] {
        let (code, out, _) = run(&[flag]);
        assert_eq!(code, Some(0), "{flag}");
        assert!(out.contains("sysdeck-owners-probe"), "{out}");
    }
}

#[test]
fn what_a_service_does_not_give_ends_with_two() {
    for args in [&[][..], &["--bogus"], &["nobody"]] {
        let (code, out, err) = run(args);
        assert_eq!(code, Some(2), "{args:?}");
        assert!(out.is_empty());
        assert!(err.contains("Try 'sysdeck-owners-probe --help'."), "{err}");
    }
}
