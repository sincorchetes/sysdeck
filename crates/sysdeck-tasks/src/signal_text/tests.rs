use ratatui::text::Line;

use super::*;
use crate::signals::Target;

fn outcome(result: Result<(), SignalError>) -> Outcome {
    Outcome {
        target: Target {
            pid: 42,
            start_ticks: 9000,
            name: "sshd".into(),
        },
        signal: Signal::Kill,
        result,
    }
}

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn every_signal_is_described() {
    let all: Vec<String> = Signal::ALL.iter().map(|s| description(*s)).collect();
    assert!(
        all.iter()
            .all(|d| !d.is_empty() && !d.starts_with("signal.")),
        "{all:?}"
    );
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len(), "each has its own words");
    assert_eq!(description(Signal::Kill), "end it now, it cannot refuse");
}

#[test]
fn a_sent_signal_is_reported_in_green() {
    let line = outcome_line(&outcome(Ok(())));
    assert_eq!(text(&line), "SIGKILL sent to 42 (sshd)");
    assert_eq!(line.style.fg, Some(palette::good()));
}

#[test]
fn each_failure_says_what_happened_in_red() {
    let cases = [
        (
            SignalError::Gone,
            "SIGKILL not sent: process 42 (sshd) is gone",
        ),
        (
            SignalError::NotPermitted,
            "SIGKILL not sent: 42 (sshd) belongs to another user and the signals service is not available",
        ),
        (
            SignalError::Protected,
            "SIGKILL not sent: process 42 is never signalled",
        ),
        (
            SignalError::Denied,
            "SIGKILL not sent to 42 (sshd): authentication refused or cancelled",
        ),
        (
            SignalError::Failed("boom".into()),
            "SIGKILL not sent to 42 (sshd): boom",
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
        t!(
            "signal_outcome.sent",
            locale = "es-ES",
            signal = "SIGTERM",
            pid = 7,
            name = "x"
        ),
        "SIGTERM enviada a 7 (x)"
    );
    assert_eq!(
        t!("signal.kill", locale = "es-ES"),
        "terminarlo ya, no puede negarse"
    );
}
