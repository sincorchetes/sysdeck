use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::host::process::{ProcessUsage, RawProcess};
use tokio::sync::mpsc;

use super::*;
use crate::scope::{Scope, ScopeNote, ScopeReport};

fn usage(pid: u32) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            name: format!("p{pid}"),
            command: format!("/bin/p{pid}"),
            ..RawProcess::default()
        },
        cpu_percent: Some(0.0),
    }
}

/// A panel on the process view, with a process list and the receiving end of the orders
/// it gives the job.
fn panel() -> (TasksPanel, mpsc::Receiver<Command>) {
    let mut panel = TasksPanel::new();
    let list = (1..=5).map(usage).collect();
    panel.apply(Box::new(Message::Processes(Ok(list))));
    panel.view = View::Processes;
    let (commands, receiver) = mpsc::channel(4);
    panel.commands = Some(commands);
    (panel, receiver)
}

fn press(panel: &mut TasksPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn render(panel: &mut TasksPanel, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| panel.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

fn report(scope: Scope, note: Option<ScopeNote>) -> Box<Message> {
    Box::new(Message::Scope(ScopeReport { scope, note }))
}

#[test]
fn opening_the_panel_gives_it_the_way_to_order_the_job() {
    let mut panel = TasksPanel::new();
    assert!(panel.commands.is_none());
    panel.on_open();
    assert!(panel.commands.is_some());
}

#[test]
fn a_asks_for_every_process_and_o_for_the_users_own() {
    let (mut panel, mut orders) = panel();
    press(&mut panel, KeyCode::Char('a'));
    assert_eq!(orders.try_recv().unwrap(), Command::ShowAll);
    press(&mut panel, KeyCode::Char('o'));
    assert_eq!(orders.try_recv().unwrap(), Command::ShowOwn);
    assert!(orders.try_recv().is_err(), "one order per key");
}

#[test]
fn the_keys_only_work_on_the_process_view() {
    let (mut panel, mut orders) = panel();
    panel.view = View::Services;
    press(&mut panel, KeyCode::Char('a'));
    press(&mut panel, KeyCode::Char('o'));
    assert!(orders.try_recv().is_err());
}

#[test]
fn the_keys_are_text_while_the_filter_is_being_typed() {
    let (mut panel, mut orders) = panel();
    press(&mut panel, KeyCode::Char('/'));
    press(&mut panel, KeyCode::Char('a'));
    assert_eq!(panel.processes.filter, "a");
    assert!(orders.try_recv().is_err());
}

#[test]
fn the_keys_do_nothing_while_a_detail_is_open() {
    let (mut panel, mut orders) = panel();
    press(&mut panel, KeyCode::Enter);
    assert!(panel.processes.detail.is_some());
    press(&mut panel, KeyCode::Char('a'));
    assert!(orders.try_recv().is_err());
    assert!(panel.processes.detail.is_some());
}

#[test]
fn a_key_with_no_job_to_order_does_nothing() {
    let (mut panel, _orders) = panel();
    panel.commands = None;
    press(&mut panel, KeyCode::Char('a'));
}

#[test]
fn a_key_while_the_job_is_not_keeping_up_does_nothing_and_does_not_wait() {
    let (mut panel, _orders) = panel();
    let (commands, _unread) = mpsc::channel(1);
    commands.try_send(Command::ShowOwn).unwrap();
    panel.commands = Some(commands);
    press(&mut panel, KeyCode::Char('a'));
}

#[test]
fn the_panel_starts_on_the_users_own_processes_with_nothing_to_say() {
    let panel = TasksPanel::new();
    assert_eq!(panel.processes.scope, Scope::Own);
    assert_eq!(panel.processes.note, None);
}

#[test]
fn a_change_of_scope_is_kept_with_its_note() {
    let (mut panel, _orders) = panel();
    panel.apply(report(Scope::Own, Some(ScopeNote::AuthenticationRequired)));
    assert_eq!(panel.processes.scope, Scope::Own);
    assert_eq!(
        panel.processes.note,
        Some(ScopeNote::AuthenticationRequired)
    );
    panel.apply(report(Scope::All, None));
    assert_eq!(panel.processes.scope, Scope::All);
    assert_eq!(
        panel.processes.note, None,
        "the new scope clears the old reason"
    );
}

#[test]
fn a_change_of_scope_closes_the_detail_and_goes_back_to_the_first_row() {
    let (mut panel, _orders) = panel();
    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Enter);
    assert!(panel.processes.detail.is_some());
    assert!(panel.captures_text());

    panel.apply(report(Scope::All, None));

    assert!(panel.processes.detail.is_none());
    assert!(!panel.captures_text(), "the keys are the shell's again");
    assert_eq!(panel.processes.selected, 0);
}

#[test]
fn the_head_says_whose_processes_these_are() {
    let (mut panel, _orders) = panel();
    assert!(render(&mut panel, 100, 12).contains("your processes"));
    panel.apply(report(Scope::All, None));
    let out = render(&mut panel, 100, 12);
    assert!(
        out.contains("all processes") && !out.contains("your processes"),
        "{out}"
    );
}

#[test]
fn a_note_is_shown_above_the_table_and_the_table_stays_visible() {
    let (mut panel, _orders) = panel();
    panel.apply(report(Scope::Own, Some(ScopeNote::AuthenticationRequired)));
    let out = render(&mut panel, 100, 12);
    assert!(
        out.contains("Authentication is required to see every process. Press a."),
        "{out}"
    );
    for want in ["PID", "/bin/p1", "/bin/p5"] {
        assert!(out.contains(want), "{want} missing in {out}");
    }
}

#[test]
fn without_a_note_the_head_keeps_its_two_lines() {
    let (mut panel, _orders) = panel();
    let out = render(&mut panel, 100, 12);
    let rows: Vec<&str> = out.lines().collect();
    let header = rows.iter().position(|l| l.contains("PID")).unwrap();
    let sort = rows.iter().position(|l| l.contains("Sorted by")).unwrap();
    assert_eq!(header - sort, 1, "{out}");
}

#[test]
fn the_help_names_the_new_keys() {
    let mut panel = TasksPanel::new();
    panel.view = View::Processes;
    let help = panel.help();
    assert!(
        help.contains("a: all processes") && help.contains("o: only mine"),
        "{help}"
    );
}
