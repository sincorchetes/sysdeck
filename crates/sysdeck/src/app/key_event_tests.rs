use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sysdeck_panel::Focus;

use super::*;
use crate::fake::{SharedLog, fake};

fn ctrl_c() -> KeyEvent {
    KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)
}

/// An app with one fake panel, with the focus in its work area.
fn in_work_area() -> (App, SharedLog) {
    let (panel, log) = fake("a");
    let mut app = App::with_panels(vec![panel]);
    app.handle_key(KeyCode::Enter);
    assert_eq!(app.focus(), Focus::Work);
    (app, log)
}

#[test]
fn a_capturing_panel_gets_the_whole_event() {
    let (mut app, log) = in_work_area();
    log.borrow_mut().capturing = true;
    app.handle_key_event(ctrl_c());
    assert_eq!(log.borrow().events, [ctrl_c()]);
    assert!(log.borrow().keys.is_empty());
}

#[test]
fn a_panel_that_is_not_capturing_gets_the_plain_key() {
    let (mut app, log) = in_work_area();
    app.handle_key_event(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE));
    assert!(log.borrow().events.is_empty());
    assert_eq!(log.borrow().keys, [(KeyCode::Char('r'), Focus::Work)]);
}

#[test]
fn the_shell_keeps_its_own_keys_with_the_sidebar_focused() {
    let (panel, log) = fake("a");
    let mut app = App::with_panels(vec![panel]);
    log.borrow_mut().capturing = true;
    app.handle_key_event(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));
    assert!(app.should_quit);
    assert!(log.borrow().events.is_empty());
}

#[test]
fn a_capturing_panel_can_give_the_focus_back_once() {
    let (mut app, log) = in_work_area();
    log.borrow_mut().capturing = true;
    log.borrow_mut().release = true;
    app.handle_key_event(ctrl_c());
    assert_eq!(app.focus(), Focus::Sidebar);
    assert!(!log.borrow().release);
}

#[test]
fn a_capturing_panel_keeps_the_focus_unless_it_asks_otherwise() {
    let (mut app, log) = in_work_area();
    log.borrow_mut().capturing = true;
    app.handle_key_event(ctrl_c());
    assert_eq!(app.focus(), Focus::Work);
}

fn message_for(panel: &'static str) -> sysdeck_panel::Update {
    sysdeck_panel::Update {
        panel,
        message: Box::new(1_u32),
    }
}

#[test]
fn a_panel_on_screen_can_give_the_focus_back_by_answering_a_message() {
    let (mut app, log) = in_work_area();
    log.borrow_mut().release = true;
    app.apply(message_for("a"));
    assert_eq!(app.focus(), Focus::Sidebar);
    assert!(!log.borrow().release, "the request is spent");
}

#[test]
fn without_a_request_a_message_leaves_the_focus_alone() {
    let (mut app, _) = in_work_area();
    app.apply(message_for("a"));
    assert_eq!(app.focus(), Focus::Work);
}

#[test]
fn a_request_from_a_panel_that_is_not_on_screen_is_dropped_and_moves_nothing() {
    let (a, _) = fake("a");
    let (b, log_b) = fake("b");
    let mut app = App::with_panels(vec![a, b]);
    app.handle_key(KeyCode::Enter);
    log_b.borrow_mut().release = true;
    app.apply(message_for("b"));
    assert_eq!(app.focus(), Focus::Work);
    assert!(!log_b.borrow().release, "it cannot fire on a later key");
}

#[test]
fn the_help_modal_takes_the_keys_before_a_capturing_panel() {
    let (mut app, log) = in_work_area();
    app.handle_key(KeyCode::Char('?'));
    log.borrow_mut().capturing = true;
    app.handle_key_event(ctrl_c());
    assert!(log.borrow().events.is_empty());
}
