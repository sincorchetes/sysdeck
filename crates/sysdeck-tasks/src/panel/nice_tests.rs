use std::sync::{Arc, Mutex};

use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::host::{
    priority::{Nice, PriorityError},
    process::{ProcessUsage, RawProcess},
};

use super::*;
use crate::{
    nice::NiceOutcome,
    scope::{Scope, ScopeReport},
    signals::Target,
};

type Changed = Arc<Mutex<Vec<(Target, Nice)>>>;

/// A setter that changes nothing: it records what it is asked and answers `result`.
struct Fake {
    result: Result<(), PriorityError>,
    changed: Changed,
}

impl NiceSetter for Fake {
    fn set(&self, target: &Target, nice: Nice) -> Result<(), PriorityError> {
        self.changed.lock().unwrap().push((target.clone(), nice));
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
            nice: -7,
            ..RawProcess::default()
        },
        cpu_percent: Some(0.0),
    }
}

/// A panel on the process view (five processes, `p1` to `p5`) whose changes go to a fake.
fn panel(result: Result<(), PriorityError>) -> (TasksPanel, Changed) {
    let mut panel = TasksPanel::new();
    let list = (1..=5).map(usage).collect();
    panel.apply(Box::new(Message::Processes(Ok(list))));
    panel.view = View::Processes;
    let changed = Changed::default();
    panel.nice_setter = Box::new(Fake {
        result,
        changed: changed.clone(),
    });
    (panel, changed)
}

fn press(panel: &mut TasksPanel, codes: &[KeyCode]) {
    for code in codes {
        assert!(panel.handle_key(*code, Focus::Work).is_empty(), "{code:?}");
    }
}

fn render(panel: &mut TasksPanel) -> String {
    let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();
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
fn capital_n_opens_the_menu_for_the_highlighted_process() {
    let (mut panel, _changed) = panel(Ok(()));
    press(
        &mut panel,
        &[KeyCode::Down, KeyCode::Down, KeyCode::Char('N')],
    );
    let menu = panel
        .processes
        .nice_menu
        .as_ref()
        .expect("the menu is open");
    assert_eq!(menu.target, target(3));
    assert!(panel.processes.menu.is_none(), "not the menu of signals");
    assert!(panel.captures_text(), "the back keys are the menu's now");
    assert!(panel.help().contains("Enter: choose"));
}

#[test]
fn there_is_no_menu_without_a_process_nor_outside_the_process_view() {
    let mut panel = TasksPanel::new();
    panel.view = View::Processes;
    press(&mut panel, &[KeyCode::Char('N')]);
    assert!(panel.processes.nice_menu.is_none());

    let (mut panel, _changed) = self::panel(Ok(()));
    panel.view = View::Services;
    press(&mut panel, &[KeyCode::Char('N')]);
    assert!(panel.processes.nice_menu.is_none());
}

#[test]
fn a_politer_niceness_is_set_at_once() {
    let (mut panel, changed) = panel(Ok(()));
    // -20, -15, -10, -5, 0, then 5.
    press(&mut panel, &[KeyCode::Char('N')]);
    press(&mut panel, &[KeyCode::Down; 5]);
    press(&mut panel, &[KeyCode::Enter]);

    assert_eq!(*changed.lock().unwrap(), [(target(1), Nice::ALL[5])]);
    assert!(panel.processes.nice_menu.is_none());
    assert_eq!(
        panel.processes.nice_outcome,
        Some(NiceOutcome {
            target: target(1),
            nice: Nice::ALL[5],
            result: Ok(()),
        })
    );
}

#[test]
fn a_greedier_niceness_asks_first_and_changes_nothing_until_confirmed() {
    let (mut panel, changed) = panel(Ok(()));
    press(&mut panel, &[KeyCode::Char('N'), KeyCode::Enter]);
    assert!(changed.lock().unwrap().is_empty());
    assert!(render(&mut panel).contains("Set niceness -20 on 1 (p1)?"));

    press(&mut panel, &[KeyCode::Char('n')]);
    assert!(changed.lock().unwrap().is_empty(), "'n' goes back");
    assert!(panel.processes.nice_menu.is_some());

    press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);
    assert_eq!(*changed.lock().unwrap(), [(target(1), Nice::ALL[0])]);
}

#[test]
fn escape_closes_the_menu_without_changing_anything() {
    let (mut panel, changed) = panel(Ok(()));
    press(&mut panel, &[KeyCode::Char('N'), KeyCode::Esc]);
    assert!(panel.processes.nice_menu.is_none());
    assert!(changed.lock().unwrap().is_empty());
    assert!(panel.processes.nice_outcome.is_none());
}

#[test]
fn a_refusal_is_kept_for_the_outcome_line() {
    let (mut panel, _changed) = panel(Err(PriorityError::Failed("boom".into())));
    press(&mut panel, &[KeyCode::Char('N'), KeyCode::Enter]);
    press(&mut panel, &[KeyCode::Char('y')]);

    let outcome = panel.processes.nice_outcome.as_ref().unwrap();
    assert_eq!(outcome.result, Err(PriorityError::Failed("boom".into())));
    assert!(render(&mut panel).contains("not changed: boom"));
}

#[test]
fn the_outcome_goes_away_with_the_next_key_in_the_list() {
    let (mut panel, _changed) = panel(Ok(()));
    press(&mut panel, &[KeyCode::Char('N')]);
    press(&mut panel, &[KeyCode::Down; 5]);
    press(&mut panel, &[KeyCode::Enter]);
    assert!(render(&mut panel).contains("Niceness of 1 (p1) set to 5"));

    press(&mut panel, &[KeyCode::Down]);
    assert!(panel.processes.nice_outcome.is_none());
}

#[test]
fn a_new_scope_closes_the_menu_and_forgets_the_outcome() {
    let (mut panel, _changed) = panel(Ok(()));
    press(&mut panel, &[KeyCode::Char('N')]);
    panel.change_scope(ScopeReport {
        scope: Scope::All,
        note: None,
    });
    assert!(panel.processes.nice_menu.is_none());
    assert!(panel.processes.nice_outcome.is_none());
}

#[test]
fn the_list_shows_every_niceness_under_its_own_column() {
    let (mut panel, _changed) = panel(Ok(()));
    let out = render(&mut panel);
    assert!(out.contains(" NI "), "{out}");
    assert!(out.contains(" -7 "), "{out}");
}
