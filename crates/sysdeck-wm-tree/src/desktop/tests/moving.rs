//! Moving the focus and the windows.

use super::*;
use Direction::{Down, Left, Right, Up};

/// `H[1 V[2 3*]]`
fn row_with_a_column() -> Desktop {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    desktop.open(WindowId(3)).unwrap();
    desktop
}

fn moved(desktop: &mut Desktop, direction: Direction) -> String {
    desktop.move_window(direction).unwrap();
    tree(desktop)
}

#[test]
fn the_focus_goes_to_the_neighbor_in_that_direction() {
    let mut desktop = row_with_a_column();
    assert!(desktop.focus(Up));
    assert_eq!(tree(&desktop), "H[1 V[2* 3]]");
    assert!(desktop.focus(Down));
    assert_eq!(tree(&desktop), "H[1 V[2 3*]]");
    assert!(desktop.focus(Left));
    assert_eq!(tree(&desktop), "H[1* V[2 3]]");
}

#[test]
fn a_container_remembers_which_of_its_windows_had_the_focus() {
    let mut desktop = row_with_a_column();
    desktop.focus(Up);
    desktop.focus(Left);
    assert!(desktop.focus(Right));
    assert_eq!(tree(&desktop), "H[1 V[2* 3]]");
}

#[test]
fn at_the_edge_the_focus_stays() {
    let mut desktop = row_with_a_column();
    for direction in [Right, Down] {
        assert!(!desktop.focus(direction));
    }
    assert_eq!(tree(&desktop), "H[1 V[2 3*]]");
    desktop.focus(Left);
    for direction in [Left, Up, Down] {
        assert!(!desktop.focus(direction));
    }
}

#[test]
fn tabs_are_left_and_right_and_a_stack_is_up_and_down() {
    let mut desktop = with_windows(2);
    desktop.set_layout(Layout::Tabbed);
    assert!(!desktop.focus(Up));
    assert!(desktop.focus(Left));
    desktop.set_layout(Layout::Stacking);
    assert!(!desktop.focus(Right));
    assert!(desktop.focus(Down));
}

#[test]
fn a_window_changes_places_with_the_one_beside_it() {
    let mut desktop = with_windows(3);
    assert_eq!(moved(&mut desktop, Left), "H[1 3* 2]");
    assert_eq!(moved(&mut desktop, Left), "H[3* 1 2]");
    assert_eq!(moved(&mut desktop, Left), "H[3* 1 2]");
    assert_eq!(moved(&mut desktop, Right), "H[1 3* 2]");
}

#[test]
fn a_window_enters_the_container_beside_it_from_the_near_side() {
    let mut desktop = row_with_a_column();
    desktop.focus(Left);
    assert_eq!(moved(&mut desktop, Right), "H[V[1* 2 3]]");

    let mut desktop = row_with_a_column();
    desktop.open(WindowId(4)).unwrap();
    desktop.focus_window(WindowId(2));
    desktop.move_window(Left).unwrap();
    desktop.move_window(Right).unwrap();
    assert_eq!(tree(&desktop), "H[1 V[2* 3 4]]");
}

#[test]
fn a_window_coming_from_the_right_goes_to_the_end_of_the_container() {
    let mut desktop = row_with_a_column();
    assert_eq!(moved(&mut desktop, Right), "H[1 V[2] 3*]");
    assert_eq!(moved(&mut desktop, Left), "H[1 V[2 3*]]");
}

#[test]
fn a_window_leaves_its_container_on_the_side_asked() {
    let mut desktop = row_with_a_column();
    assert_eq!(moved(&mut desktop, Right), "H[1 V[2] 3*]");

    let mut desktop = row_with_a_column();
    assert_eq!(moved(&mut desktop, Left), "H[1 3* V[2]]");
}

#[test]
fn a_container_emptied_by_a_move_goes_away() {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    assert_eq!(moved(&mut desktop, Left), "H[1 2*]");
}

#[test]
fn a_move_across_the_row_wraps_the_rest() {
    let mut desktop = with_windows(3);
    assert_eq!(moved(&mut desktop, Up), "V[3* H[1 2]]");

    let mut desktop = with_windows(3);
    assert_eq!(moved(&mut desktop, Down), "V[H[1 2] 3*]");
}

#[test]
fn two_windows_in_a_row_can_become_a_column() {
    let mut desktop = with_windows(2);
    assert_eq!(moved(&mut desktop, Up), "V[2* H[1]]");
}

#[test]
fn a_window_alone_does_not_move() {
    let mut desktop = with_windows(1);
    for direction in [Left, Right, Up, Down] {
        assert_eq!(moved(&mut desktop, direction), "H[1*]");
    }
}

#[test]
fn a_window_goes_up_to_the_container_ordered_that_way() {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    desktop.open(WindowId(3)).unwrap();
    desktop.split(Axis::Horizontal).unwrap();
    desktop.open(WindowId(4)).unwrap();
    assert_eq!(tree(&desktop), "H[1 V[2 H[3 4*]]]");
    assert_eq!(moved(&mut desktop, Up), "H[1 V[2 4* H[3]]]");
}

#[test]
fn a_move_says_whether_the_window_moved_or_was_at_the_edge() {
    // `H[1 V[2 3*]]`: 3 can go left (into the row), then it is at the left edge.
    let mut desktop = row_with_a_column();
    assert_eq!(desktop.move_window(Left), Ok(true));
    assert_eq!(desktop.move_window(Left), Ok(true));
    assert_eq!(desktop.move_window(Left), Ok(false));
    // The last window cannot move at all, but it is not wrapped either.
    let mut alone = with_windows(1);
    assert_eq!(alone.move_window(Up), Ok(false));
    assert_eq!(alone.move_window(Right), Ok(false));
    // An empty workspace has nothing to move.
    assert_eq!(Desktop::default().move_window(Left), Ok(false));
}
