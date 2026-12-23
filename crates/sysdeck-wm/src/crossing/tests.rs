use sysdeck_wm_tree::WindowId;

use super::*;

const LEFT: OutputId = OutputId(0);
const MIDDLE: OutputId = OutputId(1);
const RIGHT: OutputId = OutputId(2);

fn area(x: i32) -> Rect {
    Rect {
        x,
        y: 0,
        width: 100,
        height: 50,
    }
}

/// Three screens side by side, with the keyboard on the one to the left and a window on it.
fn row() -> (Desktop, Vec<(OutputId, Rect)>) {
    let mut desktop = Desktop::default();
    assert_eq!(desktop.open(WindowId(1)), Ok(()));
    assert!(desktop.add_output(MIDDLE));
    assert!(desktop.add_output(RIGHT));
    let areas = vec![(LEFT, area(0)), (MIDDLE, area(100)), (RIGHT, area(200))];
    (desktop, areas)
}

#[test]
fn an_arrow_gives_the_keyboard_to_the_screen_on_that_side() {
    let (mut desktop, areas) = row();

    assert!(focus_towards(&mut desktop, &areas, Direction::Right));
    assert_eq!(desktop.focused_output(), MIDDLE);
    assert!(focus_towards(&mut desktop, &areas, Direction::Right));
    assert_eq!(desktop.focused_output(), RIGHT);
    assert!(focus_towards(&mut desktop, &areas, Direction::Left));
    assert_eq!(desktop.focused_output(), MIDDLE);
}

#[test]
fn at_the_last_screen_the_keyboard_stays() {
    let (mut desktop, areas) = row();

    for direction in [Direction::Left, Direction::Up, Direction::Down] {
        assert!(!focus_towards(&mut desktop, &areas, direction));
        assert_eq!(desktop.focused_output(), LEFT);
    }
}

#[test]
fn a_mirror_is_no_place_to_go_and_is_passed_over() {
    let (mut desktop, areas) = row();
    assert!(desktop.set_mirror(MIDDLE, Some(LEFT)));

    assert_eq!(
        screen_towards(&desktop, &areas, Direction::Right),
        Some(RIGHT)
    );
    assert!(focus_towards(&mut desktop, &areas, Direction::Right));
    assert_eq!(desktop.focused_output(), RIGHT);
    // Going back, the mirror is not a stop either: its source is.
    assert_eq!(
        screen_towards(&desktop, &areas, Direction::Left),
        Some(LEFT)
    );
}

#[test]
fn a_window_at_the_edge_crosses_and_the_keyboard_follows_it() {
    let (mut desktop, areas) = row();

    assert_eq!(
        move_towards(&mut desktop, &areas, Direction::Right),
        Ok(true)
    );

    assert_eq!(desktop.output_of(WindowId(1)), Some(MIDDLE));
    assert_eq!(desktop.focused_output(), MIDDLE);
}

#[test]
fn a_window_that_has_room_moves_inside_its_screen_and_does_not_cross() {
    let (mut desktop, areas) = row();
    assert_eq!(desktop.open(WindowId(2)), Ok(()));

    // The second window is the right one: going left swaps the two.
    assert_eq!(
        move_towards(&mut desktop, &areas, Direction::Left),
        Ok(false)
    );

    assert_eq!(desktop.output_of(WindowId(2)), Some(LEFT));
    assert_eq!(desktop.focused_output(), LEFT);
}

#[test]
fn with_no_screen_that_way_the_window_stays() {
    let (mut desktop, areas) = row();

    assert_eq!(
        move_towards(&mut desktop, &areas, Direction::Left),
        Ok(false)
    );
    assert_eq!(move_towards(&mut desktop, &areas, Direction::Up), Ok(false));

    assert_eq!(desktop.output_of(WindowId(1)), Some(LEFT));
    assert_eq!(desktop.focused_output(), LEFT);
}

#[test]
fn a_window_does_not_cross_to_a_mirror() {
    let (mut desktop, areas) = row();
    assert!(desktop.set_mirror(MIDDLE, Some(LEFT)));

    assert_eq!(
        move_towards(&mut desktop, &areas, Direction::Right),
        Ok(true)
    );

    assert_eq!(desktop.output_of(WindowId(1)), Some(RIGHT));
    assert_eq!(desktop.focused_output(), RIGHT);
}
