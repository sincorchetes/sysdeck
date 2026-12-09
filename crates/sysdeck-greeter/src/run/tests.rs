use std::collections::VecDeque;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::backend::TestBackend;

use super::*;
use crate::testing::{Script, password_prompt, session};

fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn typed(text: &str) -> Vec<Event> {
    text.chars().map(|c| key(KeyCode::Char(c))).collect()
}

/// Gives the events one by one, and fails when they run out: a loop that asks for more than
/// the test wrote has not ended when it should.
fn events(list: Vec<Event>) -> impl FnMut() -> io::Result<Event> {
    let mut list = VecDeque::from(list);
    move || {
        list.pop_front()
            .ok_or_else(|| io::Error::other("no more events"))
    }
}

fn setup(replies: Vec<crate::ipc::Response>) -> (Terminal<TestBackend>, Screen<Script>) {
    (
        Terminal::new(TestBackend::new(80, 24)).unwrap(),
        Screen::new(Script::new(replies), vec![session("niri")]),
    )
}

#[test]
fn a_whole_login_ends_when_the_session_is_started() {
    let (mut terminal, mut screen) = setup(vec![password_prompt()]);
    let mut list = typed("ana");
    list.push(key(KeyCode::Enter));
    list.extend(typed("secret"));
    list.push(key(KeyCode::Enter));
    list.push(key(KeyCode::Enter));
    run(&mut terminal, &mut screen, events(list)).unwrap();
    assert!(screen.is_done());
    assert!(terminal.backend().to_string().contains("Starting"));
}

#[test]
fn what_is_not_a_key_press_changes_nothing() {
    let (mut terminal, mut screen) = setup(vec![]);
    let mut released = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE);
    released.kind = KeyEventKind::Release;
    // The resize and the release are read and the loop goes on, to end with the failure.
    let list = vec![Event::Resize(100, 30), Event::Key(released)];
    let error = run(&mut terminal, &mut screen, events(list)).unwrap_err();
    assert_eq!(error.to_string(), "no more events");
    assert_eq!(screen.typed(), "");
}

#[test]
fn the_screen_is_drawn_before_the_first_event() {
    let (mut terminal, mut screen) = setup(vec![]);
    run(&mut terminal, &mut screen, events(vec![])).unwrap_err();
    assert!(terminal.backend().to_string().contains("User:"));
}

#[test]
fn a_failure_reading_events_ends_the_loop() {
    let (mut terminal, mut screen) = setup(vec![]);
    let error = run(&mut terminal, &mut screen, || {
        Err(io::Error::other("the terminal is gone"))
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "the terminal is gone");
}
