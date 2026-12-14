#![allow(clippy::unwrap_used)]

use sysdeck_wm_tree::WindowId;

use super::*;
use crate::input::tests::compositor;

fn with_windows(count: u64) -> State {
    let mut state = compositor();
    for id in 1..=count {
        state.desktop.open(WindowId(id)).unwrap();
    }
    state
}

#[test]
fn the_next_key_is_waited_for() {
    let mut state = compositor();
    state.wait_for_mark(Marking::Jump);
    assert_eq!(state.marking, Some(Marking::Jump));
}

#[test]
fn a_mark_goes_to_the_focused_window_and_back_to_it() {
    let mut state = with_windows(2);
    state.marked(Marking::Set, Some('a'));
    state.desktop.focus_window(WindowId(1));
    state.marked(Marking::Jump, Some('a'));
    assert_eq!(state.desktop.focused(), Some(WindowId(2)));
}

#[test]
fn a_key_that_cannot_name_a_mark_changes_nothing() {
    let mut state = with_windows(2);
    state.marked(Marking::Set, None);
    state.marked(Marking::Jump, None);
    assert_eq!(state.desktop.focused(), Some(WindowId(2)));
    assert!(state.desktop.marks_of(WindowId(2)).is_empty());
}

#[test]
fn jumping_to_a_mark_nobody_has_leaves_the_focus() {
    let mut state = with_windows(2);
    state.marked(Marking::Jump, Some('z'));
    assert_eq!(state.desktop.focused(), Some(WindowId(2)));
}

#[test]
fn the_focused_window_is_put_away() {
    let mut state = with_windows(2);
    state.put_in_scratchpad();
    assert!(state.desktop.is_put_away(WindowId(2)));
    assert_eq!(state.desktop.focused(), Some(WindowId(1)));
}
