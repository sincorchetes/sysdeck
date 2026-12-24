use super::*;
use crate::sample::args;

fn said(list: &[&str]) -> (Result<(), u8>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = plain_in("fand", "Holds a fan.", &args(list), &mut out, &mut err);
    (
        result,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn with_no_arguments_it_says_nothing_and_goes_on() {
    assert_eq!(said(&[]), (Ok(()), String::new(), String::new()));
}

#[test]
fn the_help_says_what_the_program_is_for_and_ends_clean() {
    let (result, out, err) = said(&["-h"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(out.contains("Holds a fan.\n"), "{out}");
    assert!(out.contains("Usage: fand [-h | -V]\n"), "{out}");
    assert_eq!(said(&["--help"]).0, Err(0));
}

#[test]
fn the_version_is_one_line_with_the_name() {
    let (result, out, err) = said(&["--version"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(out.starts_with("fand "), "{out}");
    assert_eq!(out.lines().count(), 1, "{out}");
    assert_eq!(said(&["-V"]).0, Err(0));
}

#[test]
fn anything_else_is_refused_with_the_code_of_the_arguments() {
    for list in [&["--restore"][..], &["x"], &["--", "x"], &["--help=1"]] {
        let (result, out, err) = said(list);
        assert_eq!((result, out.as_str()), (Err(2), ""), "{list:?}");
        assert!(err.ends_with("Try 'fand --help'.\n"), "{err}");
    }
}

#[test]
fn the_help_ends_the_reading_where_it_is_met() {
    assert_eq!(said(&["-h", "x"]).0, Err(0));
}

/// `plain` ends the process as it was asked to. The test runs its own executable as the child,
/// with the arguments of the test harness, which no program of ours takes.
#[test]
fn a_refused_command_line_ends_the_process_with_two() {
    if std::env::var_os("SYSDECK_CLI_PLAIN_CHILD").is_some() {
        plain_or_exit("child", "A child.");
        std::process::exit(0);
    }
    let me = std::env::current_exe().unwrap();
    let output = std::process::Command::new(me)
        .args([
            "--exact",
            "plain::tests::a_refused_command_line_ends_the_process_with_two",
        ])
        .env("SYSDECK_CLI_PLAIN_CHILD", "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.starts_with("child: unknown option: --exact\n"), "{err}");
}
