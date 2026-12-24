//! `sysdeck-wm -h`, `--version`, `--check` and the arguments it refuses, as a program. None of them
//! starts the compositor, so they run with no display and no session.

#![allow(clippy::unwrap_used)]

use std::process::Command;

fn wm(arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck-wm"))
        .args(arguments)
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn the_help_says_what_follows_the_program_and_exits_zero() {
    for flag in ["-h", "--help"] {
        let (code, out, err) = wm(&[flag]);
        assert_eq!((code, err.as_str()), (Some(0), ""));
        assert!(
            out.contains("Usage: sysdeck-wm [OPTION] [PROGRAM [ARGUMENT]...]"),
            "{out}"
        );
        assert!(
            out.contains("--gpu-report") && out.contains("--check"),
            "{out}"
        );
    }
}

#[test]
fn the_version_has_the_commit_of_the_compositor_too() {
    let (code, out, err) = wm(&["--version"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.starts_with("sysdeck-wm "), "{out}");
    assert!(
        out.lines()
            .nth(1)
            .unwrap()
            .starts_with("sysdeck-compositor "),
        "{out}"
    );
}

#[test]
fn an_option_that_is_not_ours_exits_two_and_starts_nothing() {
    let (code, out, err) = wm(&["--bogus"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.ends_with("Try 'sysdeck-wm --help'.\n"), "{err}");
    let (code, _, err) = wm(&["--gpu-report", "--check"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("only one of"), "{err}");
}

#[test]
fn a_check_still_reads_the_files_it_is_given() {
    let folder = std::env::temp_dir().join(format!("sysdeck-wm-cli-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("wm.conf");
    std::fs::write(&file, "bind mod+x lock\n").unwrap();
    let (code, out, _) = wm(&["--check", file.to_str().unwrap()]);
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(code, Some(0));
    assert!(out.ends_with("wm.conf: fine\n"), "{out}");
}
