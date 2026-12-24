#![allow(clippy::unwrap_used)]

use super::*;

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

fn run_with(list: &[&str]) -> (Result<Mode, u8>, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let result = read(&args(list), &mut out, &mut err);
    (
        result,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn mode(list: &[&str]) -> Mode {
    let (result, out, err) = run_with(list);
    assert_eq!((out.as_str(), err.as_str()), ("", ""), "{list:?}");
    result.unwrap()
}

fn refused(list: &[&str]) -> String {
    let (result, out, err) = run_with(list);
    assert_eq!((result, out.as_str()), (Err(2), ""), "{list:?}");
    assert!(err.ends_with("Try 'sysdeck-window --help'.\n"), "{err}");
    err
}

#[test]
fn what_the_hand_written_reading_took_is_still_taken() {
    assert_eq!(mode(&[]), Mode::Dashboard);
    assert_eq!(mode(&["--terminal"]), Mode::Terminal);
    assert_eq!(mode(&["--apps"]), Mode::Apps);
    assert_eq!(mode(&["--power"]), Mode::Power);
    assert_eq!(mode(&["--greeter"]), Mode::Greeter);
    assert_eq!(mode(&["--panel", "wifi"]), Mode::Panel(Panel::Wifi));
    assert_eq!(mode(&["--panel=files"]), Mode::Panel(Panel::Files));
}

#[test]
fn each_mode_is_read_back_from_the_flags_it_starts_sysdeck_with() {
    for panel in Panel::ALL {
        let panel = Mode::Panel(panel);
        let given: Vec<String> = panel.arguments();
        let given: Vec<&str> = given.iter().map(String::as_str).collect();
        assert_eq!(mode(&given), panel);
    }
    for flagged in [Mode::Terminal, Mode::Apps, Mode::Power] {
        let given: Vec<String> = flagged.arguments();
        let given: Vec<&str> = given.iter().map(String::as_str).collect();
        assert_eq!(mode(&given), flagged);
    }
}

#[test]
fn every_flag_and_panel_the_help_lists_is_taken() {
    let (_, help, _) = run_with(&["-h"]);
    for (long, expected, _) in FLAGS {
        assert!(help.contains(&format!("--{long}")), "{long}: {help}");
        assert_eq!(mode(&[&format!("--{long}")]), expected);
    }
    let listed = Panel::ALL.map(Panel::key).join("|");
    assert!(help.contains(&format!("--panel {listed}")), "{help}");
    for panel in Panel::ALL {
        assert_eq!(mode(&["--panel", panel.key()]), Mode::Panel(panel));
    }
}

#[test]
fn a_panel_that_is_not_one_of_the_list_is_refused_by_name() {
    let err = refused(&["--panel", "terminal"]);
    assert!(
        err.starts_with("sysdeck-window: unknown panel: terminal\n"),
        "{err}"
    );
    assert!(refused(&["--panel", "-h"]).contains("unknown panel: -h"));
    assert!(refused(&["--panel", ""]).contains("unknown panel: \n"));
    let err = refused(&["--panel", "\u{1b}]0;x\u{7}"]);
    assert!(!err.contains('\u{1b}') && !err.contains('\u{7}'), "{err:?}");
}

#[test]
fn two_options_are_not_taken_together() {
    for list in [
        &["--terminal", "--apps"][..],
        &["--greeter", "--power"],
        &["--panel", "wifi", "--panel", "vpn"],
        &["--apps", "--panel", "wifi"],
    ] {
        let err = refused(list);
        assert!(
            err.starts_with("sysdeck-window: only one option can be given\n"),
            "{err}"
        );
    }
}

#[test]
fn what_is_not_in_the_table_is_refused_with_the_code_of_the_arguments() {
    assert!(refused(&["--other"]).contains("unknown option: --other"));
    assert!(refused(&["x"]).contains("unexpected argument: x"));
    assert!(refused(&["--terminal", "x"]).contains("unexpected argument: x"));
    assert!(refused(&["--terminal=1"]).contains("takes no value"));
    assert!(refused(&["--panel"]).contains("needs a value: --panel"));
}

#[test]
fn the_help_and_the_version_end_clean_where_they_are_met() {
    for list in [&["-h"][..], &["--help"], &["--terminal", "-h", "--bogus"]] {
        let (result, out, err) = run_with(list);
        assert_eq!((result, err.as_str()), (Err(0), ""), "{list:?}");
        assert!(out.contains("Usage: sysdeck-window [OPTION]"), "{out}");
    }
    for list in [&["--version"][..], &["-V"]] {
        let (result, out, _) = run_with(list);
        assert_eq!(result, Err(0));
        assert!(out.starts_with("sysdeck-window "), "{out}");
        assert_eq!(out.lines().count(), 1, "{out}");
    }
}
