//! The command line of `sysdeck-backup-guest-run`: `-h` and `--version` are answered by
//! `sysdeck-cli`, the three words still by `args.rs`, and what is neither ends with 2.

#![allow(clippy::unwrap_used)]

use std::process::{Command, Stdio};

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck-backup-guest-run"))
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
fn the_help_and_the_version_are_answered_with_zero_on_the_output() {
    let (code, out, err) = run(&["--help"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(
        out.contains("serve [libvirt-asks-polkit] | sweep | pin UUID"),
        "{out}"
    );
    let (code, out, err) = run(&["-V"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.starts_with("sysdeck-backup-guest-run "), "{out}");
}

#[test]
fn an_option_is_refused_by_the_table_with_two() {
    let (code, out, err) = run(&["--bogus"]);
    assert_eq!(code, Some(2));
    assert!(out.is_empty());
    assert!(
        err.contains("Try 'sysdeck-backup-guest-run --help'."),
        "{err}"
    );
}

#[test]
fn the_words_are_still_judged_by_the_library() {
    for args in [
        &["sweep", "now"][..],
        &["pin"],
        &["pin", "x"],
        &["serve", "sweep"],
    ] {
        let (code, out, err) = run(args);
        assert_eq!(code, Some(2), "{args:?}");
        assert!(out.is_empty());
        assert!(err.contains("usage: sysdeck-backup-guest-run"), "{err}");
    }
}
