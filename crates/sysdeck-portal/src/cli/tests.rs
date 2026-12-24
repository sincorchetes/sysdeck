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
fn nothing_serves_and_try_capture_takes_its_file() {
    assert_eq!(run_with(&[]).0, Ok(Command::Serve));
    assert_eq!(
        run_with(&["--try-capture", "/tmp/a.ppm"]).0,
        Ok(Command::TryCapture(PathBuf::from("/tmp/a.ppm")))
    );
}

#[test]
fn the_file_is_the_next_argument_even_if_it_looks_like_an_option() {
    assert_eq!(
        run_with(&["--try-capture", "-odd"]).0,
        Ok(Command::TryCapture(PathBuf::from("-odd")))
    );
}

#[test]
fn the_help_and_the_version_end_with_zero_on_stdout() {
    let (result, out, err) = run_with(&["--help"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    assert!(out.contains("--try-capture FILE"), "{out}");
    let (result, out, _) = run_with(&["-V"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("xdg-desktop-portal-sysdeck "), "{out}");
}

#[test]
fn what_is_not_the_one_option_with_its_file_is_refused_with_two() {
    for (wrong, said) in [
        (&["--try-capture"][..], "needs a value"),
        (&["--try-capture", "a", "b"], "unexpected"),
        (&["a"], "unexpected"),
        (&["--bogus"], "unknown option"),
    ] {
        let (result, out, err) = run_with(wrong);
        assert_eq!((result, out.as_str()), (Err(2), ""), "{wrong:?}");
        assert!(err.contains(said), "{err}");
        assert!(
            err.ends_with("Try 'xdg-desktop-portal-sysdeck --help'.\n"),
            "{err}"
        );
    }
}
