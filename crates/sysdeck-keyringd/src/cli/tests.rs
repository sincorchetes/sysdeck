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
fn nothing_serves_and_lock_locks() {
    assert_eq!(run_with(&[]).0, Ok(Command::Serve));
    assert_eq!(run_with(&["lock"]).0, Ok(Command::Lock));
    assert_eq!(run_with(&["--", "lock"]).0, Ok(Command::Lock));
}

#[test]
fn the_help_and_the_version_end_with_zero_on_stdout() {
    let (result, out, err) = run_with(&["--help"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(out.contains("[lock]"), "{out}");
    let (result, out, _) = run_with(&["-V"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-keyringd "), "{out}");
}

#[test]
fn any_other_word_or_a_second_one_is_refused_with_two() {
    for (wrong, said) in [
        (&["unlock"][..], "only command"),
        (&["Lock"], "only command"),
        (&["lock", "lock"], "no more than one"),
        (&["lock", "x"], "no more than one"),
        (&["--bogus"], "unknown option"),
    ] {
        let (result, out, err) = run_with(wrong);
        assert_eq!((result, out.as_str()), (Err(2), ""), "{wrong:?}");
        assert!(err.contains(said), "{err}");
        assert!(err.ends_with("Try 'sysdeck-keyringd --help'.\n"), "{err}");
    }
}
