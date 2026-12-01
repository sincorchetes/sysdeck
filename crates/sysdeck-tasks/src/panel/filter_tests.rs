use sysdeck_core::host::process::{ProcessUsage, RawProcess};

use super::*;
use crate::procs::ProcSort;

fn proc(pid: u32, command: &str) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            command: command.into(),
            ..RawProcess::default()
        },
        cpu_percent: None,
    }
}

fn panel() -> TasksPanel {
    let mut panel = TasksPanel::new();
    panel.apply(Box::new(Message::Processes(Ok(vec![
        proc(1, "sshd"),
        proc(2, "nginx"),
    ]))));
    panel
}

fn type_keys(panel: &mut TasksPanel, codes: &[KeyCode]) {
    for code in codes {
        assert!(panel.handle_key(*code, Focus::Work).is_empty());
    }
}

fn chars(text: &str) -> Vec<KeyCode> {
    text.chars().map(KeyCode::Char).collect()
}

#[test]
fn slash_starts_the_filter_and_takes_the_panel_to_the_processes() {
    let mut panel = panel();
    assert!(!panel.captures_text());
    type_keys(&mut panel, &[KeyCode::PageDown, KeyCode::Char('/')]);
    assert!(panel.captures_text());
    assert_eq!((panel.view, panel.scroll.offset()), (View::Processes, 0));
}

#[test]
fn typed_keys_build_the_filter_and_backspace_removes_the_last() {
    let mut panel = panel();
    type_keys(&mut panel, &[KeyCode::Char('/')]);
    type_keys(&mut panel, &chars("sshx"));
    type_keys(&mut panel, &[KeyCode::Backspace]);
    assert_eq!(panel.processes.filter, "ssh");
    type_keys(&mut panel, &[KeyCode::Backspace; 5]);
    assert_eq!(panel.processes.filter, "");
}

#[test]
fn while_typing_the_other_keys_are_text_or_nothing() {
    let mut panel = panel();
    type_keys(&mut panel, &[KeyCode::Char('/')]);
    type_keys(&mut panel, &chars("stq/"));
    type_keys(&mut panel, &[KeyCode::Tab, KeyCode::Up, KeyCode::PageDown]);
    assert_eq!(panel.processes.filter, "stq/");
    assert_eq!(panel.view, View::Processes);
    assert!(!panel.processes.tree);
    assert_eq!(panel.processes.sort, ProcSort::Cpu);
    assert_eq!(panel.scroll.offset(), 0);
}

#[test]
fn enter_keeps_the_filter_and_gives_the_keys_back() {
    let mut panel = panel();
    type_keys(&mut panel, &[KeyCode::Char('/')]);
    type_keys(&mut panel, &chars("ssh"));
    type_keys(&mut panel, &[KeyCode::Enter]);
    assert!(!panel.captures_text());
    assert_eq!(panel.processes.filter, "ssh");
    type_keys(&mut panel, &[KeyCode::Char('s')]);
    assert_eq!(panel.processes.sort, ProcSort::Memory);
}

#[test]
fn esc_drops_the_filter_and_gives_the_keys_back() {
    let mut panel = panel();
    type_keys(&mut panel, &[KeyCode::Char('/')]);
    type_keys(&mut panel, &chars("ssh"));
    type_keys(&mut panel, &[KeyCode::Esc]);
    assert!(!panel.captures_text());
    assert_eq!(panel.processes.filter, "");
}

#[test]
fn slash_again_edits_the_kept_filter() {
    let mut panel = panel();
    type_keys(&mut panel, &[KeyCode::Char('/')]);
    type_keys(&mut panel, &chars("ss"));
    type_keys(
        &mut panel,
        &[KeyCode::Enter, KeyCode::Char('/'), KeyCode::Char('h')],
    );
    assert_eq!(panel.processes.filter, "ssh");
}

#[test]
fn typing_scrolls_back_to_the_top() {
    let mut panel = panel();
    // Page keys scroll the services; in the processes they move the highlight.
    type_keys(&mut panel, &[KeyCode::PageDown]);
    assert_eq!(panel.scroll.offset(), 10);
    type_keys(&mut panel, &[KeyCode::Char('/'), KeyCode::Char('a')]);
    assert_eq!(panel.scroll.offset(), 0);
}

#[test]
fn the_help_changes_while_typing() {
    let mut panel = panel();
    assert!(panel.help().contains("/: filter"));
    type_keys(&mut panel, &[KeyCode::Char('/')]);
    assert!(panel.help().contains("Esc: clear"));
}

#[test]
fn the_slash_does_nothing_from_the_sidebar() {
    let mut panel = panel();
    panel.handle_key(KeyCode::Char('/'), Focus::Sidebar);
    assert!(!panel.captures_text());
}
