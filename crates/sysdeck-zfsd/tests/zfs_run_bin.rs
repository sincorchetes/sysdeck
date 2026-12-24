//! `sysdeck-zfs-run` as systemd starts it: one class as the argument, a request on the input and
//! the answer on the output. Nothing here reaches `zfs` or `zpool`: the request is not one.

#![allow(clippy::unwrap_used)]

use std::io::Write;
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-zfs-run");

fn run(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(BIN)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The program may end before it reads: a closed pipe is not the thing under test.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

#[test]
fn the_version_and_the_help_are_answered_on_the_output_with_zero() {
    for flag in ["--version", "-h"] {
        let output = run(&[flag], "");
        assert_eq!(output.status.code(), Some(0), "{flag}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("sysdeck-zfs-run"));
    }
}

#[test]
fn a_line_that_is_not_a_request_is_answered_with_an_error_and_no_command() {
    for class in ["read", "dataset", "pool", "create", "destroy", "key"] {
        let output = run(&[class], "this is not a request\n");
        assert_eq!(output.status.code(), Some(0), "{class}");
        let reply = String::from_utf8(output.stdout).unwrap();
        assert_eq!(reply, "error\tnot a request\n", "{class}");
    }
}

#[test]
fn a_wrong_class_ends_with_two_before_the_input_is_read() {
    for args in [&[][..], &["nope"], &["read", "key"], &["--nope"]] {
        let output = run(args, "this is not a request\n");
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("Try 'sysdeck-zfs-run --help'."),
            "{args:?}"
        );
    }
}
