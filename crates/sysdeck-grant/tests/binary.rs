//! The program itself, on the machine of the test: it changes nothing here, since the test is not
//! root and the places are the real ones.

#![allow(clippy::unwrap_used)]

use std::process::Command;

fn ran(words: &[&str]) -> (Option<i32>, String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_sysdeck-grant"))
        .args(words)
        .output()
        .unwrap();
    (
        done.status.code(),
        String::from_utf8_lossy(&done.stdout).into_owned(),
        String::from_utf8_lossy(&done.stderr).into_owned(),
    )
}

#[test]
fn the_version_ends_with_zero_and_a_line_that_is_not_one_with_two() {
    let (code, out, _) = ran(&["--version"]);
    assert_eq!(code, Some(0));
    assert!(out.starts_with("sysdeck-grant "), "{out}");
    let (code, out, err) = ran(&[]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(
        err.contains("give list, enable NAME or disable NAME"),
        "{err}"
    );
}

#[test]
fn whoever_is_not_root_is_told_so_and_nothing_is_tried() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    for verb in ["enable", "disable"] {
        let (code, out, err) = ran(&[verb, "groupd"]);
        assert_eq!((code, out.as_str()), (Some(1), ""));
        assert_eq!(err, "sysdeck-grant: enable and disable are for root\n");
    }
}
