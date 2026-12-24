//! `sysdeck-libvirt-rpc-probe`, a tool of the VM tests: it answers `-h` and `--version` and refuses an option
//! before the command word. Everything from the command word on is the tool's, as it was.

#![allow(clippy::unwrap_used)]

use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-libvirt-rpc-probe");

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
        assert!(out.contains("sysdeck-libvirt-rpc-probe"), "{out}");
    }
}

#[test]
fn an_option_before_the_command_word_ends_with_two() {
    let (code, out, err) = run(&["--bogus", "run"]);
    assert_eq!(code, Some(2));
    assert!(out.is_empty());
    assert!(
        err.contains("Try 'sysdeck-libvirt-rpc-probe --help'."),
        "{err}"
    );
}
