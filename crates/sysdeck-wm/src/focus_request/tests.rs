#![allow(clippy::unwrap_used)]

use super::*;
use crate::record::tests::{Home, compositor};
use sysdeck_wm_tree::{WindowId, WorkspaceNumber};

/// Two windows, listed, the second one with the focus.
fn two_windows(state: &mut State) -> (String, String) {
    state.desktop.open(WindowId(1)).unwrap();
    state.desktop.open(WindowId(2)).unwrap();
    let first = state.toplevels.open(WindowId(1), "one".into(), "a".into());
    let second = state.toplevels.open(WindowId(2), "two".into(), "b".into());
    (first.identifier(), second.identifier())
}

#[test]
fn the_window_asked_for_gets_the_focus_and_the_request_is_forgotten() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let (first, _) = two_windows(&mut state);
    assert_eq!(state.desktop.focused(), Some(WindowId(2)));
    focus::ask(&home.folders(), &first).unwrap();
    state.follow_focus_request_in(&home.folders());
    assert_eq!(state.desktop.focused(), Some(WindowId(1)));
    assert_eq!(focus::asked(&home.folders()), None);
}

#[test]
fn the_workspace_of_the_window_is_shown() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let (first, _) = two_windows(&mut state);
    let other = WorkspaceNumber::new(2).unwrap();
    state.desktop.show(other);
    assert_ne!(state.desktop.focused(), Some(WindowId(1)));
    focus::ask(&home.folders(), &first).unwrap();
    state.follow_focus_request_in(&home.folders());
    assert_eq!(state.desktop.current(), WorkspaceNumber::new(1).unwrap());
    assert_eq!(state.desktop.focused(), Some(WindowId(1)));
}

#[test]
fn a_window_that_is_not_there_changes_nothing_and_the_request_goes() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let (first, _) = two_windows(&mut state);
    focus::ask(&home.folders(), "nothere").unwrap();
    state.follow_focus_request_in(&home.folders());
    assert_eq!(state.desktop.focused(), Some(WindowId(2)));
    assert_eq!(focus::asked(&home.folders()), None);
    // One that closed since it was listed is not there either.
    state.desktop.close(WindowId(1));
    state.forget_window(WindowId(1));
    focus::ask(&home.folders(), &first).unwrap();
    state.follow_focus_request_in(&home.folders());
    assert_eq!(state.desktop.focused(), Some(WindowId(2)));
}

#[test]
fn nothing_is_moved_behind_the_lock_but_the_request_is_forgotten() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let (first, _) = two_windows(&mut state);
    state.lock_now();
    focus::ask(&home.folders(), &first).unwrap();
    state.follow_focus_request_in(&home.folders());
    assert_eq!(state.desktop.focused(), Some(WindowId(2)));
    assert_eq!(focus::asked(&home.folders()), None);
    assert!(!home.folders().focus_request().exists());
}

#[test]
fn what_is_not_a_request_is_forgotten_too_and_moves_nothing() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let (first, _) = two_windows(&mut state);
    std::fs::create_dir_all(&home.folders().session).unwrap();
    for text in [
        format!("window {first} extra"),
        format!("focus {first}"),
        format!("window\n{first}"),
        String::new(),
    ] {
        std::fs::write(home.folders().focus_request(), &text).unwrap();
        state.follow_focus_request_in(&home.folders());
        assert!(!home.folders().focus_request().exists(), "{text:?}");
        assert_eq!(state.desktop.focused(), Some(WindowId(2)), "{text:?}");
    }
}

#[test]
fn the_program_of_each_window_is_told_with_it() {
    let (mut state, _display) = compositor();
    let home = Home::new();
    let (first, _) = two_windows(&mut state);
    state.tell_windows_in(&home.folders());
    let told = sysdeck_monitors::record::windows(&home.folders());
    let apps: Vec<_> = told.iter().map(|w| w.app_id.as_str()).collect();
    assert_eq!(apps, ["a", "b"]);
    assert_eq!(told.first().map(|w| w.id.clone()), Some(first));
}
