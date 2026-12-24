#![allow(clippy::unwrap_used)]

use super::*;

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

/// `(what to do or the code, stdout, stderr)`.
fn run_in(locale: &str, list: &[&str]) -> (Result<Command, u8>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(&args(list), locale, &mut out, &mut err);
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn command(list: &[&str]) -> Command {
    let (result, out, err) = run_in("en-US", list);
    assert_eq!((out.as_str(), err.as_str()), ("", ""), "{list:?}");
    result.unwrap()
}

fn refused(list: &[&str]) -> String {
    let (result, out, err) = run_in("en-US", list);
    assert_eq!((result, out.as_str()), (Err(2), ""), "{list:?}");
    err
}

fn key(flag: &str, word: &str) -> Command {
    Command::Key {
        flag: flag.to_owned(),
        word: word.to_owned(),
    }
}

#[test]
fn what_the_hand_written_reading_took_is_still_taken() {
    assert_eq!(command(&[]), Command::Dashboard);
    assert_eq!(command(&["--terminal"]), Command::Terminal);
    assert_eq!(command(&["--apps"]), Command::Apps);
    assert_eq!(command(&["--power"]), Command::Power);
    for panel in ASKED_BY_NAME {
        assert_eq!(
            command(&["--panel", panel]),
            Command::Panel(panel.to_owned())
        );
    }
    for (flag, word) in [
        ("--brightness", "screen-up"),
        ("--volume", "mic-mute"),
        ("--media", "play-pause"),
        ("--touchpad", "off"),
        ("--open", "mail"),
        ("--radio", "airplane"),
    ] {
        assert_eq!(command(&[flag, word]), key(flag, word));
    }
    assert_eq!(
        command(&["--check-config", "/x/config.toml"]),
        Command::CheckConfig("/x/config.toml".into())
    );
}

#[test]
fn the_other_forms_of_a_value_are_taken_too() {
    assert_eq!(
        command(&["--panel=wifi"]),
        Command::Panel("wifi".to_owned())
    );
    assert_eq!(command(&["--volume=up"]), key("--volume", "up"));
    assert_eq!(
        command(&["--check-config=a b"]),
        Command::CheckConfig("a b".into())
    );
}

#[test]
fn a_word_of_a_key_is_judged_by_the_key_and_not_here() {
    // `desktop_keys` says what it does with a word it does not know, as before.
    assert_eq!(
        command(&["--volume", "sideways"]),
        key("--volume", "sideways")
    );
}

#[test]
fn a_value_that_looks_like_an_option_is_the_value() {
    let err = refused(&["--panel", "-h"]);
    assert!(err.starts_with("sysdeck: unknown panel: -h\n"), "{err}");
}

#[test]
fn a_panel_that_is_not_one_of_the_list_is_refused_by_name() {
    let err = refused(&["--panel", "terminal"]);
    assert!(
        err.starts_with("sysdeck: unknown panel: terminal\n"),
        "{err}"
    );
    assert!(err.ends_with("Try 'sysdeck --help'.\n"), "{err}");
}

#[test]
fn the_name_of_a_refused_panel_does_not_carry_control_characters() {
    let err = refused(&["--panel", "\u{1b}]0;x\u{7}"]);
    assert!(!err.contains('\u{1b}') && !err.contains('\u{7}'), "{err:?}");
    assert!(err.contains("unknown panel: ?]0;x?"), "{err:?}");
}

#[test]
fn two_options_are_not_taken_together() {
    for list in [
        &["--terminal", "--apps"][..],
        &["--panel", "wifi", "--panel", "vpn"],
        &["--power", "--volume", "up"],
    ] {
        let err = refused(list);
        assert!(
            err.starts_with("sysdeck: only one option can be given\n"),
            "{err}"
        );
    }
}

#[test]
fn what_is_not_in_the_table_is_refused_with_the_code_of_the_arguments() {
    assert!(refused(&["--bogus"]).contains("unknown option: --bogus"));
    assert!(refused(&["stray"]).contains("unexpected argument: stray"));
    assert!(refused(&["--terminal=1"]).contains("takes no value"));
    assert!(refused(&["--check-config"]).contains("needs a value: --check-config"));
    assert!(refused(&["--panel"]).contains("needs a value"));
}

#[test]
fn the_help_lists_every_option_and_ends_clean() {
    let (result, out, err) = run_in("en-US", &["-h"]);
    assert_eq!((result, err.as_str()), (Err(0), ""));
    for long in [
        "terminal",
        "apps",
        "power",
        "panel",
        "brightness",
        "volume",
        "media",
        "touchpad",
        "open",
        "radio",
        "check-config",
    ] {
        assert!(out.contains(&format!("--{long}")), "{long}: {out}");
    }
    assert!(out.contains("Usage: sysdeck [OPTION]"), "{out}");
    assert!(
        out.contains("wifi|vpn|ethernet|audio|bluetooth|backups|calc|files"),
        "{out}"
    );
    assert!(
        out.contains("screen-up|screen-down|keyboard-up|keyboard-down"),
        "{out}"
    );
}

#[test]
fn the_help_and_the_version_end_the_reading_where_they_are_met() {
    for list in [
        &["--help"][..],
        &["--terminal", "-h", "--bogus"],
        &["--panel", "wifi", "--help"],
    ] {
        assert_eq!(run_in("en-US", list).0, Err(0), "{list:?}");
    }
    for list in [
        &["--version"][..],
        &["-V"],
        &["--terminal", "--version", "stray"],
    ] {
        let (result, out, _) = run_in("en-US", list);
        assert_eq!(result, Err(0), "{list:?}");
        assert!(out.starts_with("sysdeck "), "{out}");
        assert_eq!(out.lines().count(), 1, "{out}");
    }
}

#[test]
fn the_help_follows_the_language() {
    let (_, english, _) = run_in("en-US", &["-h"]);
    let (_, spanish, _) = run_in("es-ES", &["-h"]);
    assert!(english.contains("Options:") && english.contains("print this help"));
    assert!(spanish.contains("Opciones:") && spanish.contains("muestra esta ayuda"));
    assert!(spanish.contains("Uso: sysdeck"), "{spanish}");
    let (_, _, err) = run_in("es-ES", &["--bogus"]);
    assert!(
        err.starts_with("sysdeck: opción desconocida: --bogus\n"),
        "{err}"
    );
    assert!(err.ends_with("Prueba 'sysdeck --help'.\n"), "{err}");
}

#[test]
fn every_word_is_in_both_catalogs_and_spanish_is_not_english() {
    let keys = [
        "about",
        "only_one",
        "unknown_panel",
        "usage",
        "options",
        "help",
        "version",
        "unknown_option",
        "missing_value",
        "takes_no_value",
        "unexpected",
        "not_text",
        "too_many",
        "too_long",
        "try_help",
        "opt_terminal",
        "opt_apps",
        "opt_power",
        "opt_panel",
        "opt_brightness",
        "opt_volume",
        "opt_media",
        "opt_touchpad",
        "opt_open",
        "opt_radio",
        "opt_check_config",
    ];
    for key in keys {
        let name = format!("cli.{key}");
        let english = t!(&name, locale = "en-US");
        let spanish = t!(&name, locale = "es-ES");
        assert_ne!(english, name, "{name} is missing in en-US");
        assert_ne!(spanish, name, "{name} is missing in es-ES");
        assert_ne!(english, spanish, "{name} is not translated");
    }
}

#[test]
fn an_argument_that_is_not_text_is_refused_not_a_panic() {
    use std::os::unix::ffi::OsStringExt;
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let bad = vec![
        OsString::from("--panel"),
        OsString::from_vec(vec![0xff, 0xfe]),
    ];
    assert_eq!(read(&bad, "en-US", &mut out, &mut err).unwrap_err(), 2);
    assert!(String::from_utf8(err).unwrap().contains("is not text"));
}

fn words_of(flag: &str) -> Vec<&'static str> {
    KEYS.iter()
        .find(|(long, _)| *long == flag)
        .map(|(_, words)| words.split('|').collect())
        .unwrap()
}

#[test]
fn the_words_of_the_help_are_the_words_the_keys_take() {
    #[cfg(feature = "display")]
    for word in words_of("brightness") {
        assert!(
            sysdeck_display::keys::Light::parse(word).is_some(),
            "{word}"
        );
    }
    #[cfg(feature = "audio")]
    for word in words_of("volume") {
        assert!(sysdeck_audio::keys::Key::parse(word).is_some(), "{word}");
    }
    #[cfg(feature = "audio")]
    for word in words_of("media") {
        assert!(sysdeck_audio::media::Key::parse(word).is_some(), "{word}");
    }
    for word in words_of("radio") {
        assert!(crate::radio::Radio::parse(word).is_some(), "{word}");
    }
    #[cfg(all(feature = "apps", feature = "mime"))]
    for word in words_of("open") {
        assert!(crate::open::Opener::parse(word).is_some(), "{word}");
    }
    assert_eq!(words_of("touchpad"), ["on", "off"]);
}
