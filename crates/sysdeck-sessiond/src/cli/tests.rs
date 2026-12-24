#![allow(clippy::unwrap_used)]

use super::*;

fn run_with(list: &[&str]) -> (Result<Command, u8>, String, String) {
    let args: Vec<OsString> = list.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(&args, &mut out, &mut err);
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn nothing_runs_and_the_power_button_acts_once() {
    assert_eq!(run_with(&[]).0, Ok(Command::Run));
    assert_eq!(run_with(&["--power-button"]).0, Ok(Command::PowerButton));
}

#[test]
fn the_help_and_the_version_end_with_zero_on_stdout() {
    let (result, out, err) = run_with(&["-h"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(out.contains("[--power-button]"), "{out}");
    let (result, out, _) = run_with(&["--version"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-sessiond "), "{out}");
}

#[test]
fn what_is_not_the_one_option_is_refused_with_two() {
    for wrong in [
        &["--bogus"][..],
        &["power-button"],
        &["--power-button", "x"],
        &["--power-button=1"],
    ] {
        let (result, out, err) = run_with(wrong);
        assert_eq!((result, out.as_str()), (Err(2), ""), "{wrong:?}");
        assert!(err.ends_with("Try 'sysdeck-sessiond --help'.\n"), "{err}");
    }
}
