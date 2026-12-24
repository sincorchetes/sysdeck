use super::*;
use crate::{
    Rest,
    sample::{args, spec},
};

/// What `handle` returned, and what it wrote to each.
fn handled(list: &[&str]) -> (Result<Vec<String>, u8>, String, String) {
    let spec = spec(Rest::Collect);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = handle(&spec, &args(list), &mut out, &mut err).map(|parsed| {
        parsed
            .given
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect()
    });
    (
        result,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

#[test]
fn arguments_that_are_right_write_nothing_and_go_on() {
    assert_eq!(
        handled(&["-q", "x"]),
        (Ok(vec!["quiet".to_owned()]), String::new(), String::new())
    );
}

#[test]
fn help_goes_to_stdout_and_ends_cleanly() {
    let (result, out, err) = handled(&["--help"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("demo 1.2.3 (abcd1234)\n"), "{out}");
    assert!(out.contains("Usage: demo"), "{out}");
    assert_eq!(err, "");
}

#[test]
fn version_goes_to_stdout_and_ends_cleanly() {
    assert_eq!(
        handled(&["-V"]),
        (
            Err(0),
            "demo 1.2.3 (abcd1234)\nsysdeck-compositor 1e8ebfa8\n".to_owned(),
            String::new()
        )
    );
}

#[test]
fn a_wrong_argument_goes_to_stderr_and_ends_with_the_code_of_usage() {
    let (result, out, err) = handled(&["--nope"]);
    assert_eq!(result, Err(2));
    assert_eq!(out, "");
    assert_eq!(err, "demo: unknown option: --nope\nTry 'demo --help'.\n");
}

#[test]
fn the_codes_are_the_usual_ones() {
    assert_eq!((OK, USAGE), (0, 2));
}

/// A pipe that is closed: `demo --help | head -0`.
struct Closed;

impl Write for Closed {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_closed_pipe_does_not_change_how_it_ends() {
    let spec = spec(Rest::Refuse);
    assert!(matches!(
        handle(&spec, &args(&["-h"]), &mut Closed, &mut Closed),
        Err(0)
    ));
    assert!(matches!(
        handle(&spec, &args(&["-z"]), &mut Closed, &mut Closed),
        Err(2)
    ));
}
