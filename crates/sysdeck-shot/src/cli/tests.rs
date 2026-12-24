#![allow(clippy::unwrap_used)]

use super::*;

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

fn run_in(locale: &str, list: &[&str]) -> (Result<Request, u8>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(&args(list), locale, &mut out, &mut err);
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn request(list: &[&str]) -> Request {
    let (result, out, err) = run_in("en-US", list);
    assert_eq!((out.as_str(), err.as_str()), ("", ""), "{list:?}");
    result.unwrap()
}

fn refused(list: &[&str]) -> String {
    let (result, out, err) = run_in("en-US", list);
    assert_eq!((result, out.as_str()), (Err(2), ""), "{list:?}");
    assert!(err.ends_with("Try 'sysdeck-shot --help'.\n"), "{err}");
    err
}

fn kept(file: &str, mode: Mode) -> Request {
    Request {
        file: PathBuf::from(file),
        mode,
    }
}

#[test]
fn what_the_compositor_starts_it_with_is_taken() {
    // The exact shapes of `sysdeck-wm` (`shot.rs`): the file, then what to keep.
    assert_eq!(
        request(&["/run/user/1000/s.raw"]),
        kept("/run/user/1000/s.raw", Mode::All)
    );
    assert_eq!(request(&["f", "--select"]), kept("f", Mode::Select));
    assert_eq!(request(&["f", "--pick"]), kept("f", Mode::Pick));
    let area = Area {
        x: 1,
        y: 2,
        width: 3,
        height: 4,
    };
    assert_eq!(
        request(&["f", "--crop", "1", "2", "3", "4"]),
        kept("f", Mode::Crop(area))
    );
}

#[test]
fn a_crop_takes_numbers_of_the_size_of_a_screen() {
    let area = Area {
        x: 0,
        y: 0,
        width: u32::MAX,
        height: 1,
    };
    assert_eq!(
        request(&["f", "--crop", "0", "0", "4294967295", "1"]),
        kept("f", Mode::Crop(area))
    );
}

#[test]
fn the_file_may_be_given_after_the_option_too() {
    assert_eq!(request(&["--select", "f"]), kept("f", Mode::Select));
}

#[test]
fn a_file_that_is_not_text_is_kept_as_it_came() {
    use std::os::unix::ffi::OsStringExt;
    let odd = OsString::from_vec(vec![b'f', 0xff]);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let list = vec![odd.clone()];
    let got = read(&list, "en-US", &mut out, &mut err).unwrap();
    assert_eq!(got.file, PathBuf::from(odd));
}

#[test]
fn what_does_not_fit_is_refused_with_the_reason_and_the_code_of_the_arguments() {
    assert!(refused(&[]).contains("give the FILE"));
    assert!(refused(&["f", "g"]).contains("give the FILE"));
    assert!(refused(&["f", "--select", "g"]).contains("give the FILE"));
    assert!(refused(&["f", "--crop", "1", "2", "3"]).contains("give the FILE"));
    assert!(refused(&["f", "--crop", "1", "2", "3", "4", "5"]).contains("give the FILE"));
    assert!(refused(&["f", "--crop"]).contains("give the FILE"));
    assert!(refused(&["f", "--crop", "1", "2", "3", "x"]).contains("four whole numbers"));
    assert!(refused(&["f", "--crop", "1", "2", "3", "-4"]).contains("unknown option: -4"));
    assert!(refused(&["f", "--crop", "1", "2", "3", "4.5"]).contains("four whole numbers"));
    assert!(refused(&["f", "--other"]).contains("unknown option: --other"));
    assert!(refused(&["f", "--select=1"]).contains("takes no value"));
}

#[test]
fn two_ways_of_keeping_are_not_taken_together() {
    for list in [
        &["f", "--select", "--pick"][..],
        &["f", "--pick", "--crop", "1", "2", "3", "4"],
        &["f", "--select", "--select"],
    ] {
        assert!(refused(list).contains("only one of"), "{list:?}");
    }
}

#[test]
fn the_help_lists_every_option_and_leaves_the_picture_alone() {
    let (result, out, err) = run_in("en-US", &["--help"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    for long in ["--select", "--pick", "--crop"] {
        assert!(out.contains(long), "{long}: {out}");
    }
    assert!(
        out.contains("Usage: sysdeck-shot FILE [--select | --pick | --crop X Y W H]"),
        "{out}"
    );
    // `-h` after a file is still the help: nothing is read, nothing is taken away.
    assert_eq!(run_in("en-US", &["f", "-h"]).0, Err(0));
    let (result, out, _) = run_in("en-US", &["-V"]);
    assert_eq!(result, Err(0));
    assert!(out.starts_with("sysdeck-shot "), "{out}");
}

#[test]
fn the_help_and_the_errors_follow_the_language() {
    let (_, spanish, _) = run_in("es-ES", &["-h"]);
    assert!(
        spanish.contains("Opciones:") && spanish.contains("Uso: sysdeck-shot"),
        "{spanish}"
    );
    assert!(spanish.contains("deja arrastrar"), "{spanish}");
    let (_, _, err) = run_in("es-ES", &["f", "--select", "--pick"]);
    assert!(
        err.starts_with("sysdeck-shot: solo se puede dar una de"),
        "{err}"
    );
    assert!(err.ends_with("Prueba 'sysdeck-shot --help'.\n"), "{err}");
}

#[test]
fn every_word_is_in_both_catalogs_and_spanish_is_not_english() {
    let keys = [
        "about",
        "opt_select",
        "opt_pick",
        "opt_crop",
        "only_one",
        "files",
        "numbers",
    ];
    for key in keys.iter().chain(sysdeck_cli::WORD_KEYS.iter()) {
        let name = format!("cli.{key}");
        let english = t!(&name, locale = "en-US");
        let spanish = t!(&name, locale = "es-ES");
        assert_ne!(english, name, "{name} is missing in en-US");
        assert_ne!(spanish, name, "{name} is missing in es-ES");
        assert_ne!(english, spanish, "{name} is not translated");
    }
}
