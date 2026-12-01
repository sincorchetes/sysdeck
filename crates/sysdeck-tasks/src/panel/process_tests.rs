use sysdeck_core::host::process::{ProcessUsage, RawProcess};

use super::*;
use crate::procs::ProcSort;

fn usage(pid: u32, cpu: f64) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            ..RawProcess::default()
        },
        cpu_percent: Some(cpu),
    }
}

fn loaded() -> TasksPanel {
    let mut panel = TasksPanel::new();
    panel.apply(Box::new(Message::Processes(Ok(vec![
        usage(1, 5.0),
        usage(2, 9.0),
    ]))));
    panel
}

fn work(panel: &mut TasksPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

#[test]
fn the_panel_starts_on_the_services() {
    assert_eq!(TasksPanel::new().view, View::Services);
}

#[test]
fn tab_switches_between_services_and_processes_and_scrolls_back_to_the_top() {
    let mut panel = loaded();
    work(&mut panel, KeyCode::PageDown);
    work(&mut panel, KeyCode::Tab);
    assert_eq!((panel.view, panel.scroll.offset()), (View::Processes, 0));
    work(&mut panel, KeyCode::Tab);
    assert_eq!(panel.view, View::Services);
}

#[test]
fn s_sorts_the_view_that_is_shown_and_leaves_the_other_alone() {
    let mut panel = loaded();
    work(&mut panel, KeyCode::Tab);
    work(&mut panel, KeyCode::Char('s'));
    assert_eq!(panel.processes.sort, ProcSort::Memory);
    assert_eq!(panel.sort, SortKey::Cpu);
    work(&mut panel, KeyCode::Tab);
    work(&mut panel, KeyCode::Char('s'));
    assert_eq!(panel.sort, SortKey::Memory);
    assert_eq!(panel.processes.sort, ProcSort::Memory);
}

#[test]
fn t_from_the_services_shows_the_process_tree() {
    let mut panel = loaded();
    work(&mut panel, KeyCode::PageDown);
    work(&mut panel, KeyCode::Char('t'));
    assert_eq!(panel.view, View::Processes);
    assert!(panel.processes.tree);
    assert_eq!(panel.scroll.offset(), 0);
}

#[test]
fn t_in_the_process_view_toggles_the_tree() {
    let mut panel = loaded();
    work(&mut panel, KeyCode::Tab);
    work(&mut panel, KeyCode::Char('t'));
    assert!(panel.processes.tree);
    work(&mut panel, KeyCode::Char('t'));
    assert!(!panel.processes.tree);
    assert_eq!(panel.view, View::Processes);
}

#[test]
fn the_tree_choice_survives_a_view_switch_and_a_new_sample() {
    let mut panel = loaded();
    work(&mut panel, KeyCode::Tab);
    work(&mut panel, KeyCode::Char('t'));
    work(&mut panel, KeyCode::Tab);
    panel.apply(Box::new(Message::Processes(Ok(vec![usage(3, 1.0)]))));
    assert!(panel.processes.tree);
}

#[test]
fn the_tab_and_tree_keys_do_nothing_from_the_sidebar() {
    let mut panel = loaded();
    panel.handle_key(KeyCode::Tab, Focus::Sidebar);
    panel.handle_key(KeyCode::Char('t'), Focus::Sidebar);
    assert_eq!(panel.view, View::Services);
    assert!(!panel.processes.tree);
}

#[test]
fn processes_replace_the_previous_ones_and_a_failure_is_kept() {
    let mut panel = loaded();
    panel.apply(Box::new(Message::Processes(Err("no proc".into()))));
    assert_eq!(panel.processes.list, Load::Failed("no proc".into()));
    panel.apply(Box::new(Message::Processes(Ok(vec![usage(7, 0.0)]))));
    assert_eq!(panel.processes.list, Load::Ready(vec![usage(7, 0.0)]));
}

#[test]
fn processes_load_independently_of_services_and_the_machine() {
    let mut panel = TasksPanel::new();
    panel.apply(Box::new(Message::Processes(Err("x".into()))));
    assert_eq!((&panel.usage, &panel.host), (&Load::Idle, &Load::Idle));
}

#[test]
fn opening_marks_the_processes_as_loading() {
    let mut panel = TasksPanel::new();
    panel.on_open();
    assert_eq!(panel.processes.list, Load::Loading);
}
