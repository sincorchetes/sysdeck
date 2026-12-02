use ratatui::text::Line;

use super::*;
use sysdeck_core::limit::Limit;

fn target() -> UnitTarget {
    UnitTarget {
        name: "nginx.service".into(),
        user: false,
    }
}

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn every_action_has_its_own_word_and_its_own_description() {
    let rows: Vec<String> = UnitAction::ALL.iter().map(|a| a.label()).collect();

    assert!(rows.iter().all(|row| !row.contains("unit.")), "{rows:?}");
    let mut words: Vec<&str> = rows.iter().map(|row| row.trim()).collect();
    words.sort_unstable();
    words.dedup();
    assert_eq!(words.len(), rows.len(), "{rows:?}");
    assert_eq!(rows[0], " restart  stop it and start it again");
    assert_eq!(rows[5], " kill     send SIGTERM to every process in it");
}

#[test]
fn the_menu_names_the_unit_and_asks_the_question_of_each_action() {
    assert_eq!(
        <UnitAction as Choice>::title(&target()),
        "Act on nginx.service"
    );
    let questions: Vec<String> = UnitAction::ALL
        .iter()
        .map(|a| a.question(&target()))
        .collect();
    assert_eq!(
        questions,
        [
            "Restart nginx.service?",
            "Reload nginx.service?",
            "Stop nginx.service?",
            "Freeze every process in nginx.service?",
            "Let nginx.service run again?",
            "Send SIGTERM to every process in nginx.service?",
        ]
    );
    assert_eq!(
        <UnitAction as Choice>::help_choose(),
        "Enter: choose · Esc: cancel"
    );
    assert_eq!(
        <UnitAction as Choice>::help_confirm(),
        "y/Enter: do it · n/Esc: back"
    );
}

#[test]
fn the_menu_asks_to_confirm_what_the_core_says_interrupts_something() {
    for action in UnitAction::ALL {
        assert_eq!(
            Choice::needs_confirmation(action),
            action.needs_confirmation()
        );
    }
}

fn outcome(result: Result<(), UnitError>) -> UnitOutcome {
    UnitOutcome {
        target: target(),
        change: Change::Action(UnitAction::Restart),
        result,
    }
}

#[test]
fn a_request_systemd_took_is_reported_in_green() {
    let line = outcome_line(&outcome(Ok(())));

    assert_eq!(text(&line), "nginx.service: restart requested");
    assert_eq!(line.style.fg, Some(palette::good()));
}

#[test]
fn each_failure_says_what_happened_in_red() {
    let cases = [
        (
            UnitError::NotOffered,
            "nginx.service: restart does not apply to this kind of unit",
        ),
        (
            UnitError::Gone,
            "nginx.service: restart not done, the unit is gone",
        ),
        (
            UnitError::Denied,
            "nginx.service: restart not done, authentication refused or cancelled",
        ),
        (
            UnitError::Failed("boom".into()),
            "nginx.service: restart not done: boom",
        ),
    ];
    for (error, want) in cases {
        let line = outcome_line(&outcome(Err(error)));
        assert_eq!(text(&line), want);
        assert_eq!(line.style.fg, Some(palette::bad()));
    }
}

#[test]
fn the_words_come_in_spanish_too() {
    assert_eq!(
        t!("unit.ask.stop", locale = "es-ES", name = "x.service"),
        "¿Parar x.service?"
    );
    assert_eq!(
        t!(
            "unit_outcome.done",
            locale = "es-ES",
            name = "x.service",
            action = "parar"
        ),
        "x.service: parar solicitado"
    );
}

fn limit_outcome(text: &str, result: Result<(), UnitError>) -> UnitOutcome {
    UnitOutcome {
        target: target(),
        change: Change::Limit(Limit::parse(text).unwrap()),
        result,
    }
}

#[test]
fn a_limit_is_told_by_its_property_and_its_value() {
    let words = |text| limit_words(Limit::parse(text).unwrap());

    assert_eq!(words("mem 2G"), "MemoryMax set to 2.0 GiB");
    assert_eq!(words("high 512M"), "MemoryHigh set to 512.0 MiB");
    assert_eq!(words("cpu 200"), "CPUWeight set to 200");
    assert_eq!(words("tasks 64"), "TasksMax set to 64");
    assert_eq!(words("io none"), "IOWeight limit removed");
}

#[test]
fn a_limit_systemd_took_says_it_lasts_until_the_next_reboot() {
    let line = outcome_line(&limit_outcome("mem 2G", Ok(())));

    assert_eq!(
        text(&line),
        "nginx.service: MemoryMax set to 2.0 GiB (until the next reboot)"
    );
    assert_eq!(line.style.fg, Some(palette::good()));
}

#[test]
fn a_limit_that_was_refused_says_so_in_red() {
    let line = outcome_line(&limit_outcome("cpu 50", Err(UnitError::Denied)));

    assert_eq!(
        text(&line),
        "nginx.service: CPUWeight set to 50 not done, authentication refused or cancelled"
    );
    assert_eq!(line.style.fg, Some(palette::bad()));
}

#[test]
fn a_menu_offers_only_what_applies_to_the_kind_of_unit() {
    let offered = |name: &str| {
        let target = UnitTarget {
            name: name.into(),
            user: false,
        };
        <UnitAction as Choice>::choices(&target)
            .iter()
            .map(|a| a.name())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        offered("a.service"),
        ["restart", "reload", "stop", "freeze", "thaw", "kill"]
    );
    assert_eq!(offered("a.scope"), ["stop", "freeze", "thaw", "kill"]);
    assert_eq!(offered("a.slice"), ["freeze", "thaw", "kill"]);
    assert!(offered("a.socket").is_empty(), "no kind, nothing to offer");
}
