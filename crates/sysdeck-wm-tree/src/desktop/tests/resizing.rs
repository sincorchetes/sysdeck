//! Making windows of the tree larger and smaller.

use super::*;

const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    width: 1000,
    height: 500,
};

/// Window and width, by window.
fn widths(desktop: &Desktop) -> Vec<(u64, u32)> {
    let mut seen: Vec<_> = desktop
        .place(SCREEN, 0)
        .windows
        .iter()
        .map(|p| (p.window.0, p.area.width))
        .collect();
    seen.sort_unstable();
    seen
}

#[test]
fn the_right_edge_moves_right_and_the_neighbor_gives_the_space() {
    let mut desktop = with_windows(2);
    desktop.focus_window(WindowId(1));
    assert!(desktop.resize_edge(Direction::Right, 100, SCREEN));
    assert_eq!(widths(&desktop), [(1, 600), (2, 400)]);
}

#[test]
fn the_left_edge_of_the_second_window_moves_left_to_make_it_larger() {
    let mut desktop = with_windows(2);
    assert!(desktop.resize_edge(Direction::Left, -100, SCREEN));
    assert_eq!(widths(&desktop), [(1, 400), (2, 600)]);
}

#[test]
fn the_screen_border_has_no_edge_to_move() {
    let mut desktop = with_windows(2);
    assert!(!desktop.resize_edge(Direction::Right, 100, SCREEN));
    assert!(!desktop.resize_edge(Direction::Up, 100, SCREEN));
    assert_eq!(widths(&desktop), [(1, 500), (2, 500)]);
}

#[test]
fn a_key_grows_towards_its_side_and_at_the_border_shrinks_that_way() {
    let mut desktop = with_windows(2);
    desktop.focus_window(WindowId(1));
    assert!(desktop.resize_towards(Direction::Right, 100, SCREEN));
    assert_eq!(widths(&desktop), [(1, 600), (2, 400)]);
    // Window 1 is at the left border: left takes the space back.
    assert!(desktop.resize_towards(Direction::Left, 100, SCREEN));
    assert_eq!(widths(&desktop), [(1, 500), (2, 500)]);
}

#[test]
fn nothing_gets_less_than_a_quarter_of_an_even_share() {
    let mut desktop = with_windows(2);
    desktop.focus_window(WindowId(1));
    assert!(desktop.resize_edge(Direction::Right, 5000, SCREEN));
    assert_eq!(widths(&desktop), [(1, 875), (2, 125)]);
}

#[test]
fn a_window_that_opens_takes_an_average_share_and_the_others_keep_their_proportions() {
    let mut desktop = with_windows(2);
    desktop.focus_window(WindowId(1));
    desktop.resize_edge(Direction::Right, 100, SCREEN);
    desktop.open(WindowId(3)).unwrap();
    // 1200 : 1000 : 800, with 3 between 1 and 2.
    assert_eq!(widths(&desktop), [(1, 400), (2, 267), (3, 333)]);
}

#[test]
fn a_window_that_closes_gives_its_space_to_the_others() {
    let mut desktop = with_windows(3);
    desktop.focus_window(WindowId(1));
    desktop.resize_edge(Direction::Right, 100, SCREEN);
    desktop.close(WindowId(3));
    assert_eq!(widths(&desktop).iter().map(|w| w.1).sum::<u32>(), 1000);
}

#[test]
fn a_swap_carries_the_size_along() {
    let mut desktop = with_windows(2);
    desktop.focus_window(WindowId(1));
    desktop.resize_edge(Direction::Right, 100, SCREEN);
    desktop.move_window(Direction::Right).unwrap();
    assert_eq!(widths(&desktop), [(1, 600), (2, 400)]);
    assert_eq!(tree(&desktop), "H[2 1*]");
}

#[test]
fn an_edge_that_the_nearest_container_does_not_have_is_found_around_it() {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    desktop.open(WindowId(3)).unwrap();
    assert_eq!(tree(&desktop), "H[1 V[2 3*]]");
    assert!(desktop.resize_edge(Direction::Left, -100, SCREEN));
    assert_eq!(widths(&desktop), [(1, 400), (2, 600), (3, 600)]);
}

#[test]
fn an_edge_exists_only_where_there_is_a_window_on_its_other_side() {
    let mut desktop = with_windows(2);
    desktop.split(Axis::Vertical).unwrap();
    desktop.open(WindowId(3)).unwrap();
    assert_eq!(tree(&desktop), "H[1 V[2 3*]]");
    let has = |window, edge| desktop.has_edge(WindowId(window), edge);
    assert!(has(1, Direction::Right));
    assert!(!has(1, Direction::Left));
    assert!(has(2, Direction::Left));
    assert!(has(2, Direction::Down));
    assert!(!has(2, Direction::Up));
    assert!(has(3, Direction::Left));
    assert!(!has(9, Direction::Left));
}
