//! `sysdeck-clipboard -h`, `--version` and the arguments it refuses, as a program: the code and the
//! text, with nothing read from the input and no clipboard asked for.

#![allow(clippy::unwrap_used)]

use std::io::Write;
use std::process::{Command, Stdio};

fn clipboard(arguments: &[&str], input: &[u8]) -> (Option<i32>, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sysdeck-clipboard"))
        .args(arguments)
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The program may leave before it reads: a closed pipe is not a failure of the test.
    let _ = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output().unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn the_help_goes_to_stdout_and_exits_zero() {
    let (code, out, err) = clipboard(&["--help"], b"");
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.contains("TYPE < CONTENT"), "{out}");
}

#[test]
fn the_version_is_one_line() {
    let (code, out, err) = clipboard(&["-V"], b"");
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn a_wrong_argument_exits_two_on_stderr() {
    for arguments in [
        &[][..],
        &["nonsense"],
        &["text/plain", "extra"],
        &["--bogus"],
    ] {
        let (code, out, err) = clipboard(arguments, b"content");
        assert_eq!((code, out.as_str()), (Some(2), ""), "{arguments:?}");
        assert!(err.ends_with("Try 'sysdeck-clipboard --help'.\n"), "{err}");
    }
}
