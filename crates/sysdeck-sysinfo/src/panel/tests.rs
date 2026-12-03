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
fn r_asks_for_a_reading_and_what_does_not_fit_in_the_queue_is_dropped() {
    let mut panel = SysinfoPanel::new();
    for _ in 0..5 {
        press(&mut panel, KeyCode::Char('r'));
    }
    assert_eq!(queued(&mut panel), [Request::Read, Request::Read]);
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

fn queued(panel: &mut SysinfoPanel) -> Vec<Request> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

#[test]
fn c_asks_kernel_org_once_and_never_while_it_is_being_asked() {
    let mut panel = SysinfoPanel::new();
    assert_eq!(panel.kernel, KernelState::NotChecked);
    press(&mut panel, KeyCode::Char('c'));
    assert_eq!(panel.kernel, KernelState::Checking);
    press(&mut panel, KeyCode::Char('c'));
    assert_eq!(
        queued(&mut panel),
        [Request::Kernel],
        "a second c is not a second request"
    );
}

#[test]
fn nothing_is_sent_to_the_network_by_any_other_key_or_by_opening_the_panel() {
    let mut panel = SysinfoPanel::new();
    let _ = panel.on_open();
    for key in [
        KeyCode::Char('r'),
        KeyCode::Char('t'),
        KeyCode::Char('j'),
        KeyCode::End,
        KeyCode::Enter,
    ] {
        press(&mut panel, key);
    }
    assert!(!queued(&mut panel).contains(&Request::Kernel));
    assert_eq!(panel.kernel, KernelState::NotChecked);
}

#[test]
fn the_answer_of_kernel_org_or_its_failure_is_kept_and_can_be_asked_again() {
    let mut panel = SysinfoPanel::new();
    press(&mut panel, KeyCode::Char('c'));
    panel.apply(Box::new(Message::Kernel(Err("no route".into()))));
    assert_eq!(panel.kernel, KernelState::Failed("no route".into()));
    press(&mut panel, KeyCode::Char('c'));
    assert_eq!(panel.kernel, KernelState::Checking);
    panel.apply(Box::new(Message::Kernel(Ok(vec![]))));
    assert_eq!(panel.kernel, KernelState::Got(vec![]));
}

#[test]
fn t_switches_between_the_weaknesses_and_the_releases() {
    let mut panel = SysinfoPanel::new();
    assert_eq!(panel.view, View::Cpu);
    press(&mut panel, KeyCode::Char('t'));
    assert_eq!(panel.view, View::Releases);
    press(&mut panel, KeyCode::Char('t'));
    assert_eq!(panel.view, View::Cpu);
}
