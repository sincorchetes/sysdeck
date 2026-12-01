use std::sync::{Arc, Mutex};

use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::host::{
    process::{ProcessUsage, RawProcess},
    signal::{Signal, SignalError},
};

use super::*;
use crate::{
    menu::Step,
    scope::{Scope, ScopeReport},
    signals::{Outcome, Target},
};

type Sent = Arc<Mutex<Vec<(Target, Signal)>>>;

/// A sender that sends nothing: it records what it is asked and answers `result`.
struct Fake {
    result: Result<(), SignalError>,
    sent: Sent,
}

impl SignalSender for Fake {
    fn send(&self, target: &Target, signal: Signal) -> Result<(), SignalError> {
        self.sent.lock().unwrap().push((target.clone(), signal));
        self.result.clone()
    }
}

fn usage(pid: u32) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            name: format!("p{pid}"),
            command: format!("/bin/p{pid}"),
            start_ticks: u64::from(pid) * 1000,
            ..RawProcess::default()
        },
        cpu_percent: Some(0.0),
    }
}

/// A panel on the process view (five processes, `p1` to `p5`) whose signals go to a fake.
fn panel(result: Result<(), SignalError>) -> (TasksPanel, Sent) {
    let mut panel = TasksPanel::new();
    let list = (1..=5).map(usage).collect();
    panel.apply(Box::new(Message::Processes(Ok(list))));
    panel.view = View::Processes;
    let sent = Sent::default();
    panel.sender = Box::new(Fake {
        result,
        sent: sent.clone(),
    });
    (panel, sent)
}

fn press(panel: &mut TasksPanel, codes: &[KeyCode]) {
    for code in codes {
        assert!(panel.handle_key(*code, Focus::Work).is_empty(), "{code:?}");
    }
}

fn render(panel: &mut TasksPanel, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| panel.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

fn target(pid: u32) -> Target {
    Target {
        pid,
        start_ticks: u64::from(pid) * 1000,
        name: format!("p{pid}"),
    }
}

#[test]
fn k_opens_the_menu_for_the_highlighted_process() {
    let (mut panel, _sent) = panel(Ok(()));
    press(
        &mut panel,
        &[KeyCode::Down, KeyCode::Down, KeyCode::Char('K')],
    );
    let menu = panel.processes.menu.as_ref().expect("the menu is open");
    assert_eq!(menu.target, target(3));
    assert!(panel.captures_text(), "the back keys are the menu's now");
    assert!(panel.help().contains("Enter: choose"));
}

#[test]
fn there_is_no_menu_without_a_process() {
    let mut panel = TasksPanel::new();
    panel.view = View::Processes;
    press(&mut panel, &[KeyCode::Char('K')]);
    assert!(panel.processes.menu.is_none());
}

#[test]
fn the_key_is_not_for_the_menu_in_the_services_or_while_typing_a_filter() {
    let (mut panel, _sent) = panel(Ok(()));
    panel.view = View::Services;
    press(&mut panel, &[KeyCode::Char('K')]);
    assert!(panel.processes.menu.is_none());

    panel.view = View::Processes;
    press(&mut panel, &[KeyCode::Char('/'), KeyCode::Char('K')]);
    assert_eq!(panel.processes.filter, "K");
    assert!(panel.processes.menu.is_none());
}

#[test]
fn choosing_confirming_and_sending_reaches_the_sender_once_and_shows_the_outcome() {
    let (mut panel, sent) = panel(Ok(()));
    press(&mut panel, &[KeyCode::Down, KeyCode::Char('K')]);
    press(&mut panel, &[KeyCode::Down, KeyCode::Enter]);
    assert!(
        sent.lock().unwrap().is_empty(),
        "nothing is sent before it is confirmed"
    );

    press(&mut panel, &[KeyCode::Char('y')]);

    assert_eq!(*sent.lock().unwrap(), [(target(2), Signal::Kill)]);
    assert!(panel.processes.menu.is_none());
    assert!(!panel.captures_text());
    assert_eq!(
        panel.processes.outcome,
        Some(Outcome {
            target: target(2),
            signal: Signal::Kill,
            result: Ok(())
        })
    );
    let out = render(&mut panel, 100, 14);
    assert!(out.contains("SIGKILL sent to 2 (p2)"), "{out}");
}

#[test]
fn a_refused_signal_says_why_above_the_table() {
    let (mut panel, _sent) = panel(Err(SignalError::Protected));
    press(
        &mut panel,
        &[KeyCode::Char('K'), KeyCode::Enter, KeyCode::Char('y')],
    );

    let out = render(&mut panel, 100, 14);

    assert!(
        out.contains("SIGTERM not sent: process 1 is never signalled"),
        "{out}"
    );
    assert!(out.contains("/bin/p5"), "the table stays: {out}");
}

#[test]
fn cancelling_sends_nothing() {
    let (mut panel, sent) = panel(Ok(()));
    press(&mut panel, &[KeyCode::Char('K'), KeyCode::Esc]);
    assert!(panel.processes.menu.is_none());

    press(
        &mut panel,
        &[KeyCode::Char('K'), KeyCode::Enter, KeyCode::Char('n')],
    );
    assert_eq!(panel.processes.menu.as_ref().unwrap().step, Step::Choosing);
    press(&mut panel, &[KeyCode::Esc]);

    assert!(sent.lock().unwrap().is_empty());
    assert_eq!(panel.processes.outcome, None);
}

#[test]
fn resuming_is_sent_straight_away() {
    let (mut panel, sent) = panel(Ok(()));
    press(&mut panel, &[KeyCode::Char('K')]);
    press(&mut panel, &[KeyCode::Down; 6]);
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(*sent.lock().unwrap(), [(target(1), Signal::Cont)]);
}

#[test]
fn the_outcome_goes_away_with_the_next_key() {
    let (mut panel, _sent) = panel(Ok(()));
    press(
        &mut panel,
        &[KeyCode::Char('K'), KeyCode::Enter, KeyCode::Char('y')],
    );
    assert!(panel.processes.outcome.is_some());
    press(&mut panel, &[KeyCode::Down]);
    assert_eq!(panel.processes.outcome, None);
}

#[test]
fn the_keys_of_the_menu_are_not_the_lists_while_it_is_open() {
    let (mut panel, _sent) = panel(Ok(()));
    press(
        &mut panel,
        &[KeyCode::Char('K'), KeyCode::Down, KeyCode::Down],
    );
    assert_eq!(
        panel.processes.selected, 0,
        "the highlight of the list did not move"
    );
    assert_eq!(panel.processes.menu.as_ref().unwrap().selected, 2);
}

#[test]
fn the_open_menu_is_drawn_over_the_table() {
    let (mut panel, _sent) = panel(Ok(()));
    press(&mut panel, &[KeyCode::Char('K')]);
    let out = render(&mut panel, 100, 24);
    assert!(out.contains("Send a signal to 1 (p1)"), "{out}");
    assert!(out.contains("SIGKILL") && out.contains("SIGUSR2"), "{out}");
}

#[test]
fn a_change_of_scope_closes_the_menu_and_forgets_the_outcome() {
    let (mut panel, _sent) = panel(Ok(()));
    press(
        &mut panel,
        &[KeyCode::Char('K'), KeyCode::Enter, KeyCode::Char('y')],
    );
    press(&mut panel, &[KeyCode::Char('K')]);
    assert!(panel.processes.menu.is_some());

    let report = ScopeReport {
        scope: Scope::All,
        note: None,
    };
    panel.apply(Box::new(Message::Scope(report)));

    assert!(panel.processes.menu.is_none());
    assert_eq!(panel.processes.outcome, None);
}

#[test]
fn the_help_names_the_key_for_signals() {
    let mut panel = TasksPanel::new();
    panel.view = View::Processes;
    assert!(panel.help().contains("K: signal"));
}
