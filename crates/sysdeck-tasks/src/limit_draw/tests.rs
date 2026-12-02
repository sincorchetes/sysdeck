use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::limit::Limits;

use super::*;
use crate::unit_action::UnitTarget;

fn prompt() -> LimitPrompt {
    LimitPrompt::new(
        UnitTarget {
            name: "nginx.service".into(),
            user: false,
        },
        Limits {
            cpu_weight: Some(200),
            memory_max: Some(2 << 30),
            ..Limits::default()
        },
    )
}

fn render(prompt: &LimitPrompt, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| draw(f, f.area(), prompt)).unwrap();
    term.backend().to_string()
}

fn typed(text: &str) -> LimitPrompt {
    LimitPrompt {
        text: text.into(),
        ..prompt()
    }
}

#[test]
fn the_box_names_the_unit_and_what_each_limit_is_now() {
    let out = render(&prompt(), 100, 24);

    assert!(out.contains("Limit nginx.service"), "{out}");
    for word in ["cpu", "io", "mem", "high", "tasks"] {
        assert!(
            out.contains(&format!(" {word} ")),
            "{word} missing in {out}"
        );
    }
    assert!(out.contains("[200]"), "the CPU weight: {out}");
    assert!(out.contains("[2.0 GiB]"), "the memory limit: {out}");
    assert!(out.contains("[-]"), "what is not set: {out}");
}

#[test]
fn the_line_being_typed_shows_with_a_cursor_and_the_help_to_go_on() {
    let out = render(&typed("mem 2G"), 100, 24);

    assert!(out.contains("> mem 2G▏"), "{out}");
    assert!(out.contains("Enter: continue"), "{out}");
}

#[test]
fn what_is_wrong_with_the_line_is_said_in_red() {
    let mut wrong = typed("swap 1G");
    wrong.step = LimitStep::Typing(Some(LimitError::UnknownKind("swap".into())));

    let lines = lines(&wrong);
    let text: Vec<String> = lines
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect();

    let at = text
        .iter()
        .position(|l| l.contains("\"swap\" is not a limit"))
        .expect("the complaint");
    assert_eq!(lines[at].style.fg, Some(palette::bad()));
}

#[test]
fn confirming_asks_the_question_for_that_limit_and_no_cursor() {
    let mut confirming = typed("mem 2G");
    confirming.step = LimitStep::Confirming(Limit::parse("mem 2G").unwrap());

    let out = render(&confirming, 120, 24);

    assert!(
        out.contains("MemoryMax set to 2.0 GiB for nginx.service, until the next reboot. Apply?"),
        "{out}"
    );
    assert!(out.contains("y/Enter: set it"), "{out}");
    assert!(!out.contains('▏'), "{out}");
}

#[test]
fn removing_a_limit_is_asked_in_its_own_words() {
    let mut confirming = typed("mem none");
    confirming.step = LimitStep::Confirming(Limit::parse("mem none").unwrap());

    let out = render(&confirming, 120, 24);

    assert!(
        out.contains("MemoryMax limit removed for nginx.service"),
        "{out}"
    );
}

#[test]
fn every_complaint_has_its_words() {
    let cases = [
        (LimitError::Empty, "Type a limit"),
        (LimitError::UnknownKind("x".into()), "\"x\" is not a limit"),
        (
            LimitError::MissingValue(LimitKind::TasksMax),
            "tasks needs a value",
        ),
        (
            LimitError::BadValue("lots".into()),
            "\"lots\" is not a value",
        ),
        (
            LimitError::OutOfRange(LimitKind::CpuWeight),
            "out of range for cpu",
        ),
    ];
    for (error, want) in cases {
        let text = error_text(&error);
        assert!(text.contains(want), "{text:?} should contain {want:?}");
        assert!(!text.contains("limit_prompt"), "{text}");
    }
}

#[test]
fn a_small_area_does_not_panic() {
    for (width, height) in [(1, 1), (10, 4), (30, 10), (60, 14)] {
        render(&prompt(), width, height);
        render(&typed("mem 2G"), width, height);
    }
}

#[test]
fn the_current_values_line_up_in_one_column() {
    let lines = lines(&prompt());

    let columns: Vec<usize> = lines
        .iter()
        .take(5)
        .map(|line| {
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            text.chars().position(|c| c == '[').expect("a value")
        })
        .collect();

    assert!(columns.windows(2).all(|w| w[0] == w[1]), "{columns:?}");
}
