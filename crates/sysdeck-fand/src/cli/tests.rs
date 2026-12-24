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
fn nothing_serves_and_restore_restores() {
    assert_eq!(run_with(&[]).0, Ok(Command::Serve));
    assert_eq!(run_with(&["--restore"]).0, Ok(Command::Restore));
}

#[test]
fn the_help_and_the_version_end_with_zero_on_stdout() {
    let (result, out, err) = run_with(&["--help"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(out.contains("[--restore]"), "{out}");
    let (result, out, _) = run_with(&["-V"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-fand "), "{out}");
}

#[test]
fn what_is_not_the_one_option_is_refused_with_two() {
    for wrong in [
        &["--bogus"][..],
        &["restore"],
        &["--restore", "x"],
        &["--restore=1"],
    ] {
        let (result, out, err) = run_with(wrong);
        assert_eq!((result, out.as_str()), (Err(2), ""), "{wrong:?}");
        assert!(err.ends_with("Try 'sysdeck-fand --help'.\n"), "{err}");
    }
}
