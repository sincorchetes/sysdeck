//! Opening, closing, splitting and the workspaces.

use super::*;

#[test]
fn a_new_window_goes_after_the_focused_one_and_takes_the_focus() {
    let mut desktop = with_windows(3);
    assert_eq!(tree(&desktop), "H[1 2 3*]");
    desktop.focus_window(WindowId(1));
    desktop.open(WindowId(4)).unwrap();
    assert_eq!(tree(&desktop), "H[1 4* 2 3]");
    assert_eq!(desktop.focused(), Some(WindowId(4)));
}

#[test]
fn closing_gives_the_focus_to_the_window_before() {
    let mut desktop = with_windows(3);
    desktop.focus_window(WindowId(2));
    assert!(desktop.close(WindowId(2)));
    assert_eq!(tree(&desktop), "H[1* 3]");
    assert!(desktop.close(WindowId(1)));
    assert_eq!(tree(&desktop), "H[3*]");
}

#[test]
fn closing_another_window_leaves_the_focus_where_it_was() {
    let mut desktop = with_windows(3);
    desktop.focus_window(WindowId(2));
    assert!(desktop.close(WindowId(1)));
    assert_eq!(tree(&desktop), "H[2* 3]");
    assert!(desktop.close(WindowId(3)));
    assert_eq!(tree(&desktop), "H[2*]");
    assert!(!desktop.close(WindowId(3)));
}

#[test]
fn a_split_holds_the_windows_opened_after_it() {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    assert_eq!(tree(&desktop), "H[1 V[2*]]");
    desktop.open(WindowId(3)).unwrap();
    assert_eq!(tree(&desktop), "H[1 V[2 3*]]");
}

#[test]
fn a_window_alone_in_its_container_is_not_wrapped_again() {
    let mut desktop = with_windows(1);
    desktop.split(Axis::Vertical).unwrap();
    assert_eq!(tree(&desktop), "V[1*]");
    desktop.split(Axis::Horizontal).unwrap();
    assert_eq!(tree(&desktop), "H[1*]");
}

#[test]
fn a_container_left_empty_goes_away() {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    desktop.split(Axis::Vertical).unwrap();
    assert!(desktop.close(WindowId(2)));
    assert_eq!(tree(&desktop), "H[1*]");
    assert!(desktop.close(WindowId(1)));
    assert_eq!(tree(&desktop), "H[]");
    assert_eq!(desktop.focused(), None);
}

#[test]
fn the_layout_is_that_of_the_container_of_the_focused_window() {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    desktop.open(WindowId(3)).unwrap();
    desktop.set_layout(Layout::Tabbed);
    assert_eq!(tree(&desktop), "H[1 T[2 3*]]");
}

#[test]
fn nothing_happens_in_an_empty_workspace() {
    let mut desktop = Desktop::default();
    desktop.split(Axis::Vertical).unwrap();
    desktop.move_window(Direction::Left).unwrap();
    desktop.send_to(number(2));
    assert!(!desktop.focus(Direction::Left));
    assert_eq!(tree(&desktop), "H[]");
}

#[test]
fn each_workspace_has_its_own_windows() {
    let mut desktop = with_windows(2);
    desktop.send_to(number(3));
    assert_eq!(desktop.current(), number(1));
    assert_eq!(tree(&desktop), "H[1*]");
    desktop.show(number(3));
    assert_eq!(tree(&desktop), "H[2*]");
    assert!(desktop.focus_window(WindowId(1)));
    assert_eq!(desktop.current().get(), 1);
    assert!(!desktop.focus_window(WindowId(9)));
    assert_eq!(desktop.current(), number(1));
}

#[test]
fn sending_a_window_to_the_workspace_shown_changes_nothing() {
    let mut desktop = with_windows(2);
    desktop.focus_window(WindowId(1));
    desktop.send_to(number(1));
    assert_eq!(tree(&desktop), "H[1* 2]");
}

#[test]
fn a_window_is_closed_in_whatever_workspace_it_is() {
    let mut desktop = with_windows(1);
    desktop.show(number(10));
    assert!(desktop.close(WindowId(1)));
    desktop.show(number(1));
    assert_eq!(tree(&desktop), "H[]");
}

#[test]
fn there_are_ten_workspaces() {
    assert_eq!(WorkspaceNumber::new(0), None);
    assert_eq!(WorkspaceNumber::new(11), None);
    assert_eq!(number(10).get(), 10);
}

#[test]
fn a_window_is_not_opened_twice_even_in_another_workspace() {
    let mut desktop = with_windows(1);
    desktop.show(number(2));
    assert_eq!(desktop.open(WindowId(1)), Err(Refused::AlreadyOpen));
    assert_eq!(tree(&desktop), "H[]");
}

#[test]
fn the_windows_of_all_workspaces_are_bounded() {
    let mut desktop = with_windows(MAX_WINDOWS as u64 - 1);
    desktop.show(number(2));
    desktop.open(WindowId(1000)).unwrap();
    assert_eq!(desktop.open(WindowId(1001)), Err(Refused::TooManyWindows));
    assert_eq!(tree(&desktop), "H[1000*]");
}

/// Two windows, then splits each holding two, until no more fit.
fn nested_to_the_limit() -> Desktop {
    let mut desktop = with_windows(2);
    for id in 3..=(crate::MAX_DEPTH as u64 + 1) {
        desktop.split(Axis::Horizontal).unwrap();
        desktop.open(WindowId(id)).unwrap();
    }
    desktop
}

#[test]
fn containers_are_not_nested_without_end() {
    let mut desktop = nested_to_the_limit();
    assert_eq!(desktop.shown().unwrap().tiled.depth(), crate::MAX_DEPTH);
    let before = tree(&desktop);
    assert_eq!(desktop.split(Axis::Vertical), Err(Refused::TooDeep));
    assert_eq!(desktop.move_window(Direction::Up), Err(Refused::TooDeep));
    assert_eq!(tree(&desktop), before);
}
