use crossterm::event::{KeyCode, KeyModifiers, MouseEvent, MouseEventKind};

use super::*;
use crate::fake::{SharedLog, fake};

fn wheel() -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::ScrollUp,
        column: 3,
        row: 4,
        modifiers: KeyModifiers::NONE,
    }
}

/// An app with one fake panel that wants the mouse, with the focus in its work area.
fn in_work_area() -> (App, SharedLog) {
    let (panel, log) = fake("a");
    log.borrow_mut().mouse_wanted = true;
    let mut app = App::with_panels(vec![panel]);
    app.handle_key(KeyCode::Enter);
    (app, log)
}

#[test]
fn the_mouse_is_wanted_only_in_the_work_area_of_a_panel_that_asks_for_it() {
    let (panel, log) = fake("a");
    let mut app = App::with_panels(vec![panel]);
    log.borrow_mut().mouse_wanted = true;
    assert!(!app.wants_mouse(), "sidebar focused");
    app.handle_key(KeyCode::Enter);
    assert!(app.wants_mouse());
    log.borrow_mut().mouse_wanted = false;
    assert!(!app.wants_mouse(), "the panel does not ask");
}

#[test]
fn the_help_modal_releases_the_mouse() {
    let (mut app, _) = in_work_area();
    app.handle_key(KeyCode::Char('?'));
    assert!(!app.wants_mouse());
}

#[test]
fn an_app_without_panels_wants_no_mouse() {
    assert!(!App::with_panels(vec![]).wants_mouse());
}

#[test]
fn a_mouse_event_reaches_the_selected_panel_and_returns_its_work() {
    let (mut app, log) = in_work_area();
    assert_eq!(app.handle_mouse(wheel()).len(), 1);
    assert_eq!(log.borrow().mice, [wheel()]);
}

#[test]
fn a_mouse_event_is_dropped_when_the_mouse_is_not_captured() {
    let (mut app, log) = in_work_area();
    app.handle_key(KeyCode::Esc);
    assert!(app.handle_mouse(wheel()).is_empty());
    assert!(log.borrow().mice.is_empty());
}
