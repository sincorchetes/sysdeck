#![allow(clippy::unwrap_used)]

use super::*;

fn run_with(list: &[&str]) -> (Result<u32, u8>, String, String) {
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
fn nothing_is_the_first_terminal_and_a_number_is_that_terminal() {
    assert_eq!(run_with(&[]).0, Ok(DEFAULT_VT));
    assert_eq!(DEFAULT_VT, 1);
    assert_eq!(run_with(&["1"]).0, Ok(1));
    assert_eq!(run_with(&["7"]).0, Ok(7));
    assert_eq!(run_with(&["--", "2"]).0, Ok(2));
}

#[test]
fn the_help_and_the_version_end_with_zero_on_stdout() {
    let (result, out, err) = run_with(&["--help"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(out.contains("[VT]"), "{out}");
    let (result, out, _) = run_with(&["-V"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-entryd "), "{out}");
}

#[test]
fn what_is_not_one_number_is_refused_with_two() {
    for (wrong, said) in [
        (&["tty1"][..], "not a number"),
        (&["-1"], "unknown option"),
        (&[""], "not a number"),
        (&["1.5"], "not a number"),
        (&["99999999999"], "not a number"),
        (&["1", "2"], "no more than one"),
        (&["--bogus"], "unknown option"),
    ] {
        let (result, out, err) = run_with(wrong);
        assert_eq!((result, out.as_str()), (Err(2), ""), "{wrong:?}");
        assert!(err.contains(said), "{err}");
        assert!(err.ends_with("Try 'sysdeck-entryd --help'.\n"), "{err}");
    }
}
