use super::*;
use crate::model::{Status, Vulnerability};

pub(crate) fn info(count: usize) -> Info {
    Info {
        vulnerabilities: (0..count)
            .map(|n| Vulnerability {
                name: format!("v{n}"),
                status: Status::Mitigated,
                detail: format!("Mitigation: {n}"),
            })
            .collect(),
        ..Info::default()
    }
}

fn ready(count: usize) -> SysinfoPanel {
    let mut panel = SysinfoPanel::new();
    panel.apply(Box::new(Message::Info(info(count))));
    panel
}

fn press(panel: &mut SysinfoPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

#[test]
fn the_cursor_moves_by_one_by_pages_and_to_the_ends_and_stays_inside() {
    let mut panel = ready(30);
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.selected, 1);
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Char('k'));
    assert_eq!(panel.selected, 0);
    press(&mut panel, KeyCode::PageDown);
    assert_eq!(panel.selected, PAGE);
    press(&mut panel, KeyCode::End);
    assert_eq!(panel.selected, 29);
    press(&mut panel, KeyCode::Down);
    assert_eq!(panel.selected, 29);
    press(&mut panel, KeyCode::Home);
    assert_eq!(panel.selected, 0);
}

#[test]
fn a_reading_with_fewer_weaknesses_brings_the_cursor_back_inside() {
    let mut panel = ready(30);
    press(&mut panel, KeyCode::End);
    panel.apply(Box::new(Message::Info(info(5))));
    assert_eq!(panel.selected, 4);
    panel.apply(Box::new(Message::Info(info(0))));
    assert_eq!(panel.selected, 0);
}

#[test]
fn nothing_is_read_until_the_panel_is_opened_and_then_once() {
    let mut panel = SysinfoPanel::new();
    assert!(matches!(panel.status, Load::Idle));
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
    assert!(matches!(panel.status, Load::Loading));
}

#[test]
fn r_asks_for_a_reading_and_a_second_r_while_one_is_waiting_is_not_queued() {
    let mut panel = SysinfoPanel::new();
    press(&mut panel, KeyCode::Char('r'));
    press(&mut panel, KeyCode::Char('r'));
    let waiting = panel.waiting.as_mut().unwrap();
    assert!(waiting.try_recv().is_ok());
    assert!(waiting.try_recv().is_err());
}

#[test]
fn keys_with_the_focus_on_the_sidebar_and_messages_of_others_are_ignored() {
    let mut panel = ready(5);
    assert!(
        panel
            .handle_key(KeyCode::Char('j'), Focus::Sidebar)
            .is_empty()
    );
    assert_eq!(panel.selected, 0);
    panel.apply(Box::new(7_u8));
    assert!(panel.info().is_some());
}

#[test]
fn the_wheel_moves_the_cursor_three_at_a_time() {
    let mut panel = ready(30);
    panel.handle_mouse(MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column: 0,
        row: 0,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert_eq!(panel.selected, 3);
}

#[test]
fn the_help_lists_the_keys() {
    let keys: Vec<_> = ready(1)
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    assert!(keys.iter().any(|k| k == "r"));
}
