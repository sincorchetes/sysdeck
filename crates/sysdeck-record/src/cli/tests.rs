#![allow(clippy::unwrap_used)]

use super::*;
use crate::frames::Crop;
use crate::quality::Quality;
use crate::sound::Sound;

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

fn run_in(locale: &str, list: &[&str]) -> (Result<Args, u8>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(&args(list), locale, &mut out, &mut err);
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn taken(list: &[&str]) -> Args {
    let (result, out, err) = run_in("en-US", list);
    assert_eq!((out.as_str(), err.as_str()), ("", ""), "{list:?}");
    result.unwrap()
}

fn refused(list: &[&str]) -> String {
    let (result, out, err) = run_in("en-US", list);
    assert_eq!((result.map(|_| ()), out.as_str()), (Err(2), ""), "{list:?}");
    assert!(err.ends_with("Try 'sysdeck-record --help'.\n"), "{err}");
    err
}

#[test]
fn what_the_window_manager_starts_it_with_is_taken() {
    // The shapes of `crates/sysdeck-wm/src/record.rs` and `record/request.rs`.
    assert_eq!(taken(&[]), Args::default());
    let screen = taken(&["--sound", "desktop", "--output", "DP-9"]);
    assert_eq!(
        (screen.sound, screen.output.as_deref()),
        (Sound::Desktop, Some("DP-9"))
    );
    let window = taken(&[
        "--quality",
        "high",
        "--folder",
        "/home/alice/Clips",
        "--window",
        "Ab3x9",
    ]);
    assert_eq!(window.quality, Quality::High);
    assert_eq!(window.folder, Some("/home/alice/Clips".into()));
    assert_eq!(window.window.as_deref(), Some("Ab3x9"));
    let area = taken(&["--sound", "mic", "--area", "10", "20", "300", "200"]);
    assert_eq!(
        area.area,
        Some(Crop {
            x: 10,
            y: 20,
            width: 300,
            height: 200
        })
    );
}

#[test]
fn a_value_that_looks_like_an_option_is_the_value() {
    assert_eq!(taken(&["--output", "-odd"]).output.as_deref(), Some("-odd"));
    assert!(refused(&["--sound", "--output", "DP-1"]).contains("--sound needs"));
}

#[test]
fn the_numbers_of_an_area_go_with_it_and_with_nothing_else() {
    assert!(refused(&["1", "2", "3", "4"]).contains("unknown argument 1"));
    assert!(refused(&["--area", "1", "2", "3", "4", "5"]).contains("four numbers"));
    assert!(
        refused(&["--area", "1", "2", "3", "4", "--area", "5", "6", "7", "8"])
            .contains("four numbers")
    );
    assert!(refused(&["--sound", "mic", "x"]).contains("unknown argument x"));
}

#[test]
fn the_help_lists_every_option_and_the_words_it_gives_are_taken() {
    let (result, help, err) = run_in("en-US", &["-h"]);
    assert_eq!((result.map(|_| ()), err.as_str()), (Err(0), ""));
    for (long, words, _) in WITH_VALUE {
        assert!(
            help.contains(&format!("--{long} {words}")),
            "{long}: {help}"
        );
    }
    assert!(help.contains("--area"), "{help}");
    for word in ["mic", "desktop", "both"] {
        assert!(Sound::parse(word).is_some(), "{word}");
    }
    for word in ["low", "medium", "high"] {
        assert!(Quality::parse(word).is_some(), "{word}");
    }
    assert!(
        help.contains("mic|desktop|both") && help.contains("low|medium|high"),
        "{help}"
    );
}

#[test]
fn the_help_and_the_version_end_clean_where_they_are_met() {
    for list in [
        &["--help"][..],
        &["--sound", "mic", "-h"],
        &["--area", "1", "-h"],
    ] {
        assert_eq!(run_in("en-US", list).0.map(|_| ()), Err(0), "{list:?}");
    }
    let (result, out, _) = run_in("en-US", &["--version"]);
    assert_eq!(result.map(|_| ()), Err(0));
    assert!(out.starts_with("sysdeck-record "), "{out}");
}

#[test]
fn what_is_not_in_the_table_is_refused_with_the_code_of_the_arguments() {
    assert!(refused(&["--format", "gif"]).contains("unknown option: --format"));
    assert!(refused(&["--sound"]).contains("needs a value: --sound"));
    assert!(refused(&["--area=1"]).contains("takes no value"));
    assert!(refused(&["--area", "1", "2", "3", "-4"]).contains("unknown option: -4"));
}

#[test]
fn the_folder_must_be_text_and_a_complete_path() {
    use std::os::unix::ffi::OsStringExt;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let odd = vec![
        OsString::from("--folder"),
        OsString::from_vec(vec![b'/', 0xff]),
    ];
    assert_eq!(read(&odd, "en-US", &mut out, &mut err).map(|_| ()), Err(2));
    assert!(String::from_utf8(err).unwrap().contains("is not text"));
}

#[test]
fn the_help_and_the_errors_follow_the_language() {
    let (_, spanish, _) = run_in("es-ES", &["-h"]);
    assert!(
        spanish.contains("Opciones:") && spanish.contains("Uso: sysdeck-record"),
        "{spanish}"
    );
    assert!(spanish.contains("graba"), "{spanish}");
    let (_, _, err) = run_in("es-ES", &["--bogus"]);
    assert!(
        err.starts_with("sysdeck-record: opción desconocida: --bogus\n"),
        "{err}"
    );
    assert!(err.ends_with("Prueba 'sysdeck-record --help'.\n"), "{err}");
}

#[test]
fn every_word_is_in_both_catalogs_and_spanish_is_not_english() {
    let own = [
        "about",
        "opt_sound",
        "opt_quality",
        "opt_folder",
        "opt_output",
        "opt_area",
        "opt_window",
    ];
    for key in own.iter().chain(sysdeck_cli::WORD_KEYS.iter()) {
        let name = format!("cli.{key}");
        let english = t!(&name, locale = "en-US");
        let spanish = t!(&name, locale = "es-ES");
        assert_ne!(english, name, "{name} is missing in en-US");
        assert_ne!(spanish, name, "{name} is missing in es-ES");
        assert_ne!(english, spanish, "{name} is not translated");
    }
}
