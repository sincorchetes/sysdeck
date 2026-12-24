#![allow(clippy::unwrap_used)]

use super::*;

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

fn run_with(list: &[&str]) -> (Result<Command, u8>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(&args(list), &mut out, &mut err);
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn command(list: &[&str]) -> Command {
    let (result, out, err) = run_with(list);
    assert_eq!((out.as_str(), err.as_str()), ("", ""), "{list:?}");
    result.unwrap()
}

fn refused(list: &[&str]) -> String {
    let (result, out, err) = run_with(list);
    assert_eq!((result, out.as_str()), (Err(2), ""), "{list:?}");
    assert!(err.ends_with("Try 'sysdeck-wm --help'.\n"), "{err}");
    err
}

fn run(list: &[&str]) -> Command {
    Command::Run(args(list))
}

#[test]
fn no_arguments_run_the_compositor_with_no_program() {
    assert_eq!(command(&[]), run(&[]));
}

#[test]
fn a_program_and_its_arguments_are_given_as_they_came() {
    assert_eq!(command(&["foot"]), run(&["foot"]));
    assert_eq!(
        command(&["foot", "-e", "htop"]),
        run(&["foot", "-e", "htop"])
    );
}

#[test]
fn the_flags_after_the_program_are_the_programs_not_ours() {
    assert_eq!(command(&["foot", "-h"]), run(&["foot", "-h"]));
    assert_eq!(command(&["foot", "--help"]), run(&["foot", "--help"]));
    assert_eq!(command(&["foot", "--version"]), run(&["foot", "--version"]));
    assert_eq!(command(&["foot", "-V"]), run(&["foot", "-V"]));
    assert_eq!(
        command(&["foot", "--gpu-report", "--check", "--"]),
        run(&["foot", "--gpu-report", "--check", "--"])
    );
    assert_eq!(command(&["foot", "--bogus"]), run(&["foot", "--bogus"]));
}

#[test]
fn two_dashes_end_our_options_and_the_rest_is_untouched() {
    assert_eq!(
        command(&["--", "-odd-program", "--arg"]),
        run(&["-odd-program", "--arg"])
    );
    assert_eq!(command(&["--", "--help"]), run(&["--help"]));
    assert_eq!(command(&["--", "--"]), run(&["--"]));
    assert_eq!(
        command(&["--", "-h", "--version"]),
        run(&["-h", "--version"])
    );
}

#[test]
fn a_program_that_is_not_text_is_given_as_it_came() {
    use std::os::unix::ffi::OsStringExt;
    let odd = OsString::from_vec(vec![b'x', 0xff]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let list = vec![OsString::from("--"), odd.clone(), OsString::from("a")];
    let result = read(&list, &mut out, &mut err).unwrap();
    assert_eq!(result, Command::Run(vec![odd, OsString::from("a")]));
}

#[test]
fn the_modes_are_taken_and_leave_nothing_to_run() {
    assert_eq!(command(&["--gpu-report"]), Command::GpuReport);
    assert_eq!(command(&["--hdr-status"]), Command::HdrStatus);
    assert_eq!(command(&["--check"]), Command::Check(args(&[])));
    assert_eq!(
        command(&["--check", "a.conf", "wm-rules.conf"]),
        Command::Check(args(&["a.conf", "wm-rules.conf"]))
    );
}

#[test]
fn a_file_of_a_check_that_starts_with_a_dash_needs_the_two_dashes() {
    // The hand-written reading took everything after `--check` as a file; now, as in every tool,
    // a name that starts with a dash is given after `--`.
    assert!(refused(&["--check", "-weird.conf"]).contains("unknown option: -w"));
    assert_eq!(
        command(&["--check", "--", "--odd.conf", "-h"]),
        Command::Check(args(&["--odd.conf", "-h"]))
    );
    assert_eq!(
        command(&["--check", "a.conf", "-h"]),
        Command::Check(args(&["a.conf", "-h"]))
    );
}

#[test]
fn a_mode_takes_no_program_and_only_one_mode_is_given() {
    assert!(refused(&["--gpu-report", "foot"]).contains("takes no program and no file"));
    assert!(refused(&["--hdr-status", "foot"]).contains("takes no program and no file"));
    for list in [
        &["--gpu-report", "--hdr-status"][..],
        &["--check", "--gpu-report"],
        &["--hdr-status", "--check", "a"],
    ] {
        assert!(refused(list).contains("only one of"), "{list:?}");
    }
}

#[test]
fn an_option_that_is_not_ours_before_the_program_is_refused() {
    let err = refused(&["--bogus"]);
    assert!(
        err.starts_with("sysdeck-wm: unknown option: --bogus\n"),
        "{err}"
    );
    assert!(refused(&["-x", "foot"]).contains("unknown option: -x"));
    assert!(refused(&["--gpu-report=1"]).contains("takes no value"));
}

#[test]
fn the_help_and_the_version_are_ours_only_before_the_program() {
    for list in [
        &["-h"][..],
        &["--help"],
        &["--gpu-report", "--help"],
        &["--check", "-h"],
    ] {
        let (result, out, err) = run_with(list);
        assert_eq!((result, err.as_str()), (Err(0), ""), "{list:?}");
        assert!(out.contains("Usage: sysdeck-wm"), "{out}");
    }
    let (result, out, _) = run_with(&["--version"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-wm "), "{out}");
    assert!(out.contains("sysdeck-compositor "), "{out}");
    assert_eq!(run_with(&["-V"]).0, Err(0));
}

#[test]
fn the_help_lists_the_modes_and_says_what_follows_the_program() {
    let (_, out, _) = run_with(&["-h"]);
    for long in ["--gpu-report", "--hdr-status", "--check"] {
        assert!(out.contains(long), "{long}: {out}");
    }
    assert!(out.contains("[OPTION] [PROGRAM [ARGUMENT]...]"), "{out}");
    assert!(
        out.contains("everything after PROGRAM is the program's"),
        "{out}"
    );
}
