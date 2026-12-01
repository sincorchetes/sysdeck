use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::host::process::{ProcessUsage, RawProcess};

use super::*;

fn usage(pid: u32, cpu: f64) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            name: format!("p{pid}"),
            ..RawProcess::default()
        },
        cpu_percent: Some(cpu),
    }
}

/// `count` equally idle processes, so the rows go by pid.
fn panel_with(count: u32) -> TasksPanel {
    let mut panel = TasksPanel::new();
    let list = (1..=count).map(|pid| usage(pid, 0.0)).collect();
    panel.apply(Box::new(Message::Processes(Ok(list))));
    panel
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

fn opened() -> TasksPanel {
    let mut panel = panel_with(5);
    press(&mut panel, &[KeyCode::Tab, KeyCode::Down, KeyCode::Enter]);
    panel
}

#[test]
fn enter_in_the_processes_opens_the_detail_of_the_highlighted_row() {
    let panel = opened();
    let detail = panel.processes.detail.as_ref().unwrap();
    assert_eq!(detail.latest.process.pid, 2);
    assert!(panel.captures_text(), "the back keys are the panel's now");
    assert!(panel.help().contains("Esc/Enter: back"));
}

#[test]
fn enter_in_the_services_opens_nothing() {
    let mut panel = panel_with(5);
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.processes.detail.is_none());
    assert!(!panel.captures_text());
}

#[test]
fn enter_without_processes_opens_nothing() {
    let mut panel = TasksPanel::new();
    press(&mut panel, &[KeyCode::Tab, KeyCode::Enter]);
    assert!(panel.processes.detail.is_none());
}

#[test]
fn every_back_key_closes_the_detail_and_keeps_the_highlight() {
    for back in [
        KeyCode::Esc,
        KeyCode::Enter,
        KeyCode::Left,
        KeyCode::Char('h'),
        KeyCode::Char('q'),
    ] {
        let mut panel = opened();
        press(&mut panel, &[back]);
        assert!(panel.processes.detail.is_none(), "{back:?}");
        assert!(!panel.captures_text(), "{back:?}");
        assert_eq!(panel.processes.selected, 1, "{back:?}");
    }
}

#[test]
fn the_other_keys_leave_the_detail_open_and_scroll_it() {
    let mut panel = opened();
    press(
        &mut panel,
        &[KeyCode::Char('x'), KeyCode::Char('s'), KeyCode::Tab],
    );
    assert!(panel.processes.detail.is_some());
    assert_eq!(panel.view, View::Processes);
    press(&mut panel, &[KeyCode::Char('j'), KeyCode::PageDown]);
    assert_eq!(panel.scroll.offset(), 11);
    press(&mut panel, &[KeyCode::Esc]);
    assert_eq!(panel.scroll.offset(), 0, "closing goes back to the top");
}

#[test]
fn a_new_reading_feeds_the_open_detail() {
    let mut panel = opened();
    panel.apply(Box::new(Message::Processes(Ok(vec![usage(2, 33.0)]))));
    let detail = panel.processes.detail.as_ref().unwrap();
    assert_eq!(detail.cpu.values(), [0.0, 33.0]);
}

#[test]
fn changing_the_order_or_the_filter_goes_back_to_the_first_row() {
    for keys in [
        vec![KeyCode::Char('s')],
        vec![KeyCode::Char('t')],
        vec![KeyCode::Char('/'), KeyCode::Char('p')],
        vec![KeyCode::Tab, KeyCode::Tab],
    ] {
        let mut panel = panel_with(5);
        press(&mut panel, &[KeyCode::Tab, KeyCode::Down, KeyCode::Down]);
        assert_eq!(panel.processes.selected, 2);
        press(&mut panel, &keys);
        assert_eq!(panel.processes.selected, 0, "{keys:?}");
    }
}

#[test]
fn opening_a_detail_goes_back_to_the_top_of_the_scroll() {
    let mut panel = panel_with(40);
    let down = [KeyCode::Tab, KeyCode::PageDown, KeyCode::PageDown];
    press(&mut panel, &down);
    render(&mut panel, 80, 10);
    assert!(panel.scroll.offset() > 0, "the highlight pulled the table");
    press(&mut panel, &[KeyCode::Enter]);
    assert_eq!(panel.scroll.offset(), 0);
}

#[test]
fn the_detail_replaces_the_table() {
    let mut panel = opened();
    let out = render(&mut panel, 80, 30);
    assert!(out.contains("Process 2: p2"), "{out}");
    assert!(!out.contains("Sorted by"), "{out}");
}

#[test]
fn the_highlighted_row_stays_in_view_as_it_moves() {
    let mut panel = panel_with(40);
    let down = [KeyCode::Tab, KeyCode::PageDown, KeyCode::PageDown];
    press(&mut panel, &down);
    press(&mut panel, &[KeyCode::PageDown]);
    let out = render(&mut panel, 80, 12);
    assert!(out.contains("   31 "), "row 31 is shown: {out}");
    press(&mut panel, &[KeyCode::PageUp; 3]);
    let out = render(&mut panel, 80, 12);
    assert!(out.contains("    1 "), "back at the top: {out}");
}
