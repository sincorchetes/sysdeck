use super::*;
use crate::{Rest, Words, sample::spec};

#[test]
fn the_help_says_the_version_what_it_is_for_and_how_to_call_it() {
    let text = help(&spec(Rest::Refuse));
    assert!(
        text.starts_with("demo 1.2.3 (abcd1234)\nsysdeck-compositor 1e8ebfa8\nA demo.\n\n"),
        "{text}"
    );
    assert!(
        text.contains("\n\nUsage: demo [OPTIONS]\n\nOptions:\n"),
        "{text}"
    );
}

#[test]
fn every_option_has_a_row_and_the_texts_line_up() {
    let text = help(&spec(Rest::Refuse));
    let rows: Vec<&str> = text
        .lines()
        .skip_while(|line| *line != "Options:")
        .skip(1)
        .collect();
    assert_eq!(
        rows,
        [
            "  -q, --quiet              say less",
            "  -a, --all                say all",
            "  -p, --panel ID           open this panel",
            "      --check-config FILE  check a file",
            "  -h, --help               print this help",
            "  -V, --version            print the version",
        ]
    );
}

#[test]
fn the_help_speaks_the_words_it_is_given() {
    let mut in_spanish = spec(Rest::Refuse);
    in_spanish.words = Words {
        usage: "Uso",
        options: "Opciones",
        help: "muestra esta ayuda",
        ..Words::EN
    };
    let text = help(&in_spanish);
    assert!(text.contains("Uso: demo [OPTIONS]"), "{text}");
    assert!(text.contains("Opciones:\n"), "{text}");
    assert!(text.contains("  muestra esta ayuda\n"), "{text}");
}

#[test]
fn a_program_with_no_options_still_has_help_and_version() {
    let mut bare = spec(Rest::Refuse);
    bare.options = &[];
    let text = help(&bare);
    assert!(
        text.ends_with(
            "Options:\n  -h, --help     print this help\n  -V, --version  print the version\n"
        ),
        "{text}"
    );
}

#[test]
fn each_fault_says_what_is_wrong_and_where_to_look() {
    let spec = spec(Rest::Refuse);
    let tail = "Try 'demo --help'.\n";
    for (wrong, line) in [
        (Fault::Unknown("--x".into()), "demo: unknown option: --x\n"),
        (
            Fault::MissingValue("--panel".into()),
            "demo: needs a value: --panel\n",
        ),
        (
            Fault::TakesNoValue("--quiet=1".into()),
            "demo: takes no value: --quiet=1\n",
        ),
        (
            Fault::Unexpected("file".into()),
            "demo: unexpected argument: file\n",
        ),
        (Fault::NotText("f?".into()), "demo: is not text: f?\n"),
        (Fault::TooMany, "demo: too many arguments\n"),
        (Fault::TooLong, "demo: an argument is too long\n"),
    ] {
        assert_eq!(fault(&spec, &wrong), format!("{line}{tail}"));
    }
}

#[test]
fn what_would_move_the_cursor_is_not_echoed() {
    let spec = spec(Rest::Refuse);
    let text = fault(&spec, &Fault::Unknown("--a\u{1b}[2Jb\nc".into()));
    assert!(
        text.starts_with("demo: unknown option: --a?[2Jb?c\n"),
        "{text:?}"
    );
    assert!(!text.contains('\u{1b}'));
}

#[test]
fn a_long_argument_is_cut_when_it_is_echoed() {
    let spec = spec(Rest::Refuse);
    let at = "x".repeat(SHOWN);
    assert!(fault(&spec, &Fault::Unknown(at.clone())).contains(&format!(": {at}\n")));
    let over = "x".repeat(SHOWN + 1);
    assert!(fault(&spec, &Fault::Unknown(over)).contains(&format!(": {at}...\n")));
}
