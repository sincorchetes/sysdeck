use ratatui::text::Line;

use super::*;

fn target() -> Target {
    Target {
        pid: 42,
        start_ticks: 9000,
        name: "sshd".into(),
    }
}

fn outcome(result: Result<(), PriorityError>) -> NiceOutcome {
    NiceOutcome {
        target: target(),
        nice: Nice::ALL[5],
        result,
    }
}

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn every_niceness_has_its_own_words_and_shows_its_value() {
    let rows: Vec<String> = Nice::ALL.iter().map(|n| n.label()).collect();
    assert!(
        rows.iter().all(|row| !row.contains("nice.level")),
        "{rows:?}"
    );
    let mut words: Vec<&str> = rows.iter().map(|row| row[5..].trim()).collect();
    words.sort_unstable();
    words.dedup();
    assert_eq!(words.len(), rows.len(), "each has its own words: {rows:?}");
    assert_eq!(rows[0], " -20  takes the CPU before anything else");
    assert_eq!(rows[4], "   0  normal (the default)");
    assert_eq!(rows[8], "  19  lowest, only when the CPU is idle");
}

#[test]
fn the_menu_names_the_process_and_asks_the_question() {
    assert_eq!(
        <Nice as Choice>::title(&target()),
        "Set the priority of 42 (sshd)"
    );
    assert_eq!(
        Nice::ALL[0].question(&target()),
        "Set niceness -20 on 42 (sshd)?"
    );
    assert_eq!(
        <Nice as Choice>::help_choose(),
        "Enter: choose · Esc: cancel"
    );
    assert_eq!(
        <Nice as Choice>::help_confirm(),
        "y/Enter: apply · n/Esc: back"
    );
}

#[test]
fn a_change_is_reported_in_green() {
    let line = outcome_line(&outcome(Ok(())));
    assert_eq!(text(&line), "Niceness of 42 (sshd) set to 5");
    assert_eq!(line.style.fg, Some(palette::good()));
}

#[test]
fn each_failure_says_what_happened_in_red() {
    let cases = [
        (
            PriorityError::Gone,
            "Niceness not changed: process 42 (sshd) is gone",
        ),
        (
            PriorityError::NotPermitted,
            "Niceness of 42 (sshd) not changed: a lower niceness, or another user's process, needs the priority service, which is not available",
        ),
        (
            PriorityError::Denied,
            "Niceness of 42 (sshd) not changed: authentication refused or cancelled",
        ),
        (
            PriorityError::Failed("boom".into()),
            "Niceness of 42 (sshd) not changed: boom",
        ),
    ];
    for (error, want) in cases {
        let line = outcome_line(&outcome(Err(error)));
        assert_eq!(text(&line), want);
        assert_eq!(line.style.fg, Some(palette::bad()));
    }
}
