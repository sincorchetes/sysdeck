//! `sysdeck -h`, `--version` and the arguments it refuses, as a program: the code and the text, with
//! no screen. None of these starts the interface, so they run with no terminal.

#![allow(clippy::unwrap_used)]

use std::process::Command;

fn sysdeck(language: &str, arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck"))
        .args(arguments)
        .env_remove("LANGUAGE")
        .env("LC_ALL", language)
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
    let (code, out, err) = sysdeck("en_US.UTF-8", &["--help"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.contains("Usage: sysdeck [OPTION]"), "{out}");
    assert!(out.contains("--check-config FILE"), "{out}");
}

#[test]
fn the_help_is_in_the_language_of_the_user() {
    let (code, out, _) = sysdeck("es_ES.UTF-8", &["-h"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("Uso: sysdeck [OPTION]"), "{out}");
}

#[test]
fn the_version_is_one_line_with_the_commit() {
    for flag in ["--version", "-V"] {
        let (code, out, err) = sysdeck("en_US.UTF-8", &[flag]);
        assert_eq!((code, err.as_str()), (Some(0), ""));
        let expected = format!("sysdeck {} (", env!("CARGO_PKG_VERSION"));
        assert!(out.starts_with(&expected), "{out}");
        assert_eq!(out.lines().count(), 1, "{out}");
    }
}

#[test]
fn a_wrong_argument_exits_two_on_stderr_and_starts_nothing() {
    for arguments in [
        &["--bogus"][..],
        &["--panel", "nowhere"],
        &["--terminal", "--apps"],
        &["stray"],
    ] {
        let (code, out, err) = sysdeck("en_US.UTF-8", arguments);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{arguments:?}");
        assert!(err.starts_with("sysdeck: "), "{err}");
        assert!(err.ends_with("Try 'sysdeck --help'.\n"), "{err}");
    }
}
