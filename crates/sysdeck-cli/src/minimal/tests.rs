#![allow(clippy::unwrap_used)]

use super::*;
use crate::sample::args;

fn said(list: &[&str]) -> (Result<Vec<String>, u8>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = minimal_in(
        "probe",
        "A probe.",
        "run VG LV",
        &args(list),
        &mut out,
        &mut err,
    );
    (
        result,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn what_follows_the_command_word_comes_back_untouched() {
    let (result, out, err) = said(&["run", "vg0", "tm", "--stall-ms", "5", "--verbose", "-h"]);
    assert_eq!(
        result,
        Ok(["run", "vg0", "tm", "--stall-ms", "5", "--verbose", "-h"]
            .map(String::from)
            .to_vec())
    );
    assert!(out.is_empty() && err.is_empty());
}

#[test]
fn no_arguments_is_an_empty_list_for_the_tool_to_judge() {
    assert_eq!(said(&[]).0, Ok(Vec::new()));
}

#[test]
fn the_help_says_the_usage_and_ends_clean() {
    let (result, out, err) = said(&["-h"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(out.contains("A probe.\n"), "{out}");
    assert!(out.contains("Usage: probe run VG LV\n"), "{out}");
    assert_eq!(said(&["--help"]).0, Err(0));
}

#[test]
fn the_version_is_one_line_with_the_name() {
    let (result, out, _) = said(&["--version"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("probe "), "{out}");
    assert_eq!(out.lines().count(), 1, "{out}");
    assert_eq!(said(&["-V"]).0, Err(0));
}

#[test]
fn an_option_before_the_command_word_is_refused() {
    let (result, out, err) = said(&["--bogus", "run"]);
    assert_eq!((result, out.as_str()), (Err(2), ""));
    assert!(err.ends_with("Try 'probe --help'.\n"), "{err}");
}

#[test]
fn an_argument_that_is_not_text_is_refused() {
    use std::os::unix::ffi::OsStringExt;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let list = [OsString::from("run"), OsString::from_vec(vec![0xff, 0xfe])];
    let result = minimal_in("probe", "A probe.", "run", &list, &mut out, &mut err);
    assert_eq!(result, Err(2));
    let err = String::from_utf8(err).unwrap();
    assert!(err.starts_with("probe: an argument is not text\n"), "{err}");
    assert!(err.ends_with("Try 'probe --help'.\n"), "{err}");
}

/// `minimal` reads the arguments of the process. The test runs its own executable as the child,
/// after a `--` that the harness and the parser both end the options at: what is left is the name
/// of the test, which the child says as the parser gave it.
#[test]
fn the_arguments_of_the_process_are_the_ones_read() {
    const NAME: &str = "the_arguments_of_the_process_are_the_ones_read";
    if std::env::var_os("SYSDECK_CLI_MINIMAL_CHILD").is_some() {
        println!("GOT {:?}", minimal("child", "A child.", "x"));
        return;
    }
    let me = std::env::current_exe().unwrap();
    let output = std::process::Command::new(me)
        .args(["--", NAME])
        .env("SYSDECK_CLI_MINIMAL_CHILD", "1")
        .env("RUST_TEST_NOCAPTURE", "1")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&output.stdout);
    assert!(out.contains(&format!("GOT Ok([\"{NAME}\"])")), "{out}");
}
