#![allow(clippy::unwrap_used)]

use sysdeck_compositor::reexports::calloop::EventLoop;
use sysdeck_compositor::reexports::wayland_server::Display;

use super::*;
use crate::app::App;
use crate::sync::ExplicitSync;

fn compositor() -> State {
    let events: EventLoop<'static, App> = EventLoop::try_new().unwrap();
    let display: Display<State> = Display::new().unwrap();
    let sync = ExplicitSync::new(events.handle());
    State::new(
        &display.handle(),
        events.get_signal(),
        "unused".into(),
        sync,
        events.handle(),
    )
    .unwrap()
}

fn a_window(state: &mut State, number: u64) -> ForeignToplevelHandle {
    state
        .toplevels
        .open(WindowId(number), "title".into(), "app".into())
}

#[test]
fn what_a_program_says_it_is_called_has_no_control_characters_and_an_end() {
    assert_eq!(clean("plain"), "plain");
    assert_eq!(clean("a\u{1b}[31mb\n\tc"), "a[31mbc");
    assert_eq!(clean(&"x".repeat(1000)).chars().count(), LONGEST);
    assert_eq!(clean(&"x".repeat(LONGEST)).chars().count(), LONGEST);
    assert_eq!(clean(""), "");
    // What is cut is characters, not bytes: nothing is left halfway.
    assert_eq!(clean(&"ñ".repeat(1000)).chars().count(), LONGEST);
}

#[test]
fn a_handle_is_of_the_window_it_was_made_for_and_of_no_other() {
    let mut state = compositor();
    let first = a_window(&mut state, 5);
    let second = a_window(&mut state, 6);
    assert_eq!(state.toplevels.window_of(&first), Some(WindowId(5)));
    assert_eq!(state.toplevels.window_of(&second), Some(WindowId(6)));
    let stranger = state.toplevels.open(WindowId(7), "x".into(), "y".into());
    state.forget_window(WindowId(7));
    assert_eq!(state.toplevels.window_of(&stranger), None);
}

#[test]
fn the_handle_of_a_window_gives_its_identifier_and_is_none_for_one_that_is_not_there() {
    let mut state = compositor();
    let handle = a_window(&mut state, 5);
    let found = state.toplevels.handle_of(WindowId(5)).unwrap();
    assert_eq!(found.identifier(), handle.identifier());
    assert!(!handle.identifier().is_empty());
    assert!(state.toplevels.handle_of(WindowId(9)).is_none());
}

#[test]
fn a_window_that_goes_is_forgotten_and_its_handle_is_closed() {
    let mut state = compositor();
    let handle = a_window(&mut state, 5);
    assert!(!handle.is_closed());
    state.forget_window(WindowId(5));
    assert!(handle.is_closed());
    assert!(state.toplevels.handle_of(WindowId(5)).is_none());
    assert_eq!(state.toplevels.window_of(&handle), None);
    // A window that was not there is not an error.
    state.forget_window(WindowId(5));
    state.forget_window(WindowId(77));
}

#[test]
fn a_window_is_told_again_only_when_its_title_or_its_program_changed() {
    assert!(!renamed(("t", "a"), ("t", "a")));
    assert!(renamed(("t", "a"), ("other", "a")));
    assert!(renamed(("t", "a"), ("t", "other")));
    assert!(renamed(("t", "a"), ("other", "other")));
    // A title that moves to the other place is not the same.
    assert!(renamed(("t", "a"), ("a", "t")));
    assert!(!renamed(("", ""), ("", "")));
}
