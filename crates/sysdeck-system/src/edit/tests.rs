use sysdeck_panel::PanelView;

use super::*;
use crate::testing::{loaded, press, sent, snapshot};

fn type_text(panel: &mut SystemPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

fn clear(panel: &mut SystemPanel) {
    for _ in 0..40 {
        press(panel, KeyCode::Backspace);
    }
}

fn go_to(panel: &mut SystemPanel, row: Row) {
    press(panel, KeyCode::Home);
    while panel.row() != row {
        press(panel, KeyCode::Char('j'));
    }
}

#[test]
fn what_is_typed_is_checked_by_the_rules_of_its_row() {
    let s = snapshot();
    assert_eq!(
        command_for(Row::Hostname, "desk", &s),
        Ok(Command::SetHostname("desk".into()))
    );
    assert!(command_for(Row::Hostname, "bad name", &s).is_err());
    assert_eq!(
        command_for(Row::Zone, "UTC", &s),
        Ok(Command::SetZone("UTC".into()))
    );
    assert!(
        command_for(Row::Zone, "Europe/Narnia", &s)
            .unwrap_err()
            .contains("Narnia")
    );
    assert!(command_for(Row::Zone, "../x", &s).is_err());
    assert!(command_for(Row::Language, "en-US", &s).is_err());
    assert!(command_for(Row::Keymap, "us", &s).is_ok());
    assert!(command_for(Row::Pretty, "a\u{1b}", &s).is_err());
}

#[test]
fn without_a_list_of_zones_only_the_shape_is_checked() {
    let mut s = snapshot();
    s.zones.clear();
    assert!(command_for(Row::Zone, "Europe/Narnia", &s).is_ok());
}

#[test]
fn enter_opens_the_box_with_what_the_row_says_and_a_valid_answer_sends_it() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text());
    clear(&mut panel);
    type_text(&mut panel, "desk");
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text());
    assert_eq!(sent(&mut panel), [Command::SetHostname("desk".into())]);
}

#[test]
fn the_box_starts_from_the_current_value() {
    let mut panel = loaded();
    go_to(&mut panel, Row::Zone);
    press(&mut panel, KeyCode::Enter);
    // Sent as it is, the box gives back the zone it started from.
    press(&mut panel, KeyCode::Enter);
    assert_eq!(sent(&mut panel), [Command::SetZone("Europe/Madrid".into())]);
}

#[test]
fn a_wrong_answer_keeps_the_box_open_and_says_why() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Enter);
    clear(&mut panel);
    type_text(&mut panel, "bad name");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text(), "still open, with what was typed");
    assert!(panel.notice.is_some());
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn the_time_service_is_switched_without_a_box() {
    let mut panel = loaded();
    go_to(&mut panel, Row::Ntp);
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text());
    assert_eq!(sent(&mut panel), [Command::SetNtp(false)]);
}

#[test]
fn a_machine_without_a_time_service_says_so() {
    let mut panel = loaded();
    if let sysdeck_panel::Load::Ready(s) = &mut panel.status {
        s.time.as_mut().unwrap().can_ntp = false;
    }
    go_to(&mut panel, Row::Ntp);
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.is_some());
}

#[test]
fn a_click_on_a_row_acts_on_it() {
    let mut panel = loaded();
    panel.hits = vec![(5, 3)];
    panel.handle_mouse(crossterm::event::MouseEvent {
        kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
        column: 2,
        row: 5,
        modifiers: crossterm::event::KeyModifiers::NONE,
    });
    assert_eq!(panel.row(), Row::Ntp);
    assert_eq!(sent(&mut panel), [Command::SetNtp(false)]);
}
