//! `sysdeck-shot -h`, `--version` and the arguments it refuses, as a program: the code and the text,
//! and that the picture it was given is still there, since nothing was read.

#![allow(clippy::unwrap_used)]

use std::process::Command;

fn shot(arguments: &[&std::ffi::OsStr]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck-shot"))
        .args(arguments)
        .env("LC_ALL", "en_US.UTF-8")
        .env_remove("WAYLAND_DISPLAY")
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
    let (code, out, err) = shot(&["--help".as_ref()]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.contains("--crop"), "{out}");
}

#[test]
fn the_version_is_one_line() {
    let (code, out, err) = shot(&["--version".as_ref()]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn a_wrong_argument_exits_two_and_does_not_take_the_picture_away() {
    let file = std::env::temp_dir().join(format!("sysdeck-shot-cli-{}.raw", std::process::id()));
    std::fs::write(&file, b"not a picture").unwrap();
    let (code, out, err) = shot(&[file.as_os_str(), "--bogus".as_ref()]);
    let still_there = file.exists();
    let _ = std::fs::remove_file(&file);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.ends_with("Try 'sysdeck-shot --help'.\n"), "{err}");
    assert!(still_there, "a refused command line took the file away");
}
