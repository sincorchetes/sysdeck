#![allow(clippy::unwrap_used)]

use super::*;

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

fn run_with(list: &[&str]) -> (Result<String, u8>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(&args(list), &mut out, &mut err);
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn refused(list: &[&str]) -> String {
    let (result, out, err) = run_with(list);
    assert_eq!((result, out.as_str()), (Err(2), ""), "{list:?}");
    assert!(err.ends_with("Try 'sysdeck-clipboard --help'.\n"), "{err}");
    err
}

#[test]
fn the_types_the_other_programs_give_are_taken() {
    // `sysdeck-shot` gives image/png; the history and the search give what was copied.
    for kind in [
        "image/png",
        "text/plain",
        "text/html",
        "application/x-a+b.c",
    ] {
        assert_eq!(run_with(&[kind]).0, Ok(kind.to_owned()), "{kind}");
    }
}

#[test]
fn a_type_after_the_two_dashes_is_taken_too() {
    assert_eq!(
        run_with(&["--", "text/plain"]).0,
        Ok("text/plain".to_owned())
    );
}

#[test]
fn what_is_not_one_type_of_content_is_refused_with_the_code_of_the_arguments() {
    assert!(refused(&[]).contains("give one TYPE"));
    assert!(refused(&["text/plain", "image/png"]).contains("give one TYPE"));
    for wrong in [
        "",
        "text",
        "text/",
        "/plain",
        "text/pl ain",
        "a/b/c",
        "text/plain;x=y",
    ] {
        assert!(
            refused(&[wrong]).contains("not a type of content"),
            "{wrong}"
        );
    }
    let long = format!("a/{}", "b".repeat(100));
    assert!(refused(&[&long]).contains("not a type of content"));
    assert!(refused(&["--other"]).contains("unknown option: --other"));
}

#[test]
fn a_type_that_is_not_text_is_refused_not_a_panic() {
    use std::os::unix::ffi::OsStringExt;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let odd = vec![OsString::from_vec(b"text/\xff".to_vec())];
    assert_eq!(read(&odd, &mut out, &mut err), Err(2));
    assert!(
        String::from_utf8(err)
            .unwrap()
            .contains("not a type of content")
    );
}

#[test]
fn the_help_and_the_version_end_clean_and_take_nothing_in() {
    for list in [&["-h"][..], &["--help"], &["text/plain", "-h"]] {
        let (result, out, err) = run_with(list);
        assert_eq!((result, err.as_str()), (Err(0), ""), "{list:?}");
        assert!(
            out.contains("Usage: sysdeck-clipboard TYPE < CONTENT"),
            "{out}"
        );
    }
    let (result, out, _) = run_with(&["--version"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-clipboard "), "{out}");
    assert_eq!(out.lines().count(), 1, "{out}");
}
