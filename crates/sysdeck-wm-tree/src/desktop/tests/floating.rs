use super::*;

const SCREEN: Rect = Rect {
    x: 0,
    y: 0,
    width: 1000,
    height: 600,
};

fn at(x: i32, y: i32) -> Rect {
    Rect {
        x,
        y,
        width: 200,
        height: 100,
    }
}

fn floating(desktop: &Desktop) -> Vec<u64> {
    let shown = desktop.shown().unwrap();
    shown.floating.iter().map(|f| f.window.0).collect()
}

/// Window 1 tiled, 2 and 3 floating with 3 on top.
fn two_floating() -> Desktop {
    let mut desktop = with_windows(3);
    desktop.float(WindowId(2), at(10, 10));
    desktop.float(WindowId(3), at(20, 20));
    desktop
}

#[test]
fn a_window_that_floats_leaves_the_tree_and_keeps_the_focus() {
    let mut desktop = with_windows(2);
    assert!(desktop.float(WindowId(2), at(10, 10)));
    assert_eq!(tree(&desktop), "H[1*]");
    assert_eq!(floating(&desktop), [2]);
    assert_eq!(desktop.focused(), Some(WindowId(2)));
    assert!(!desktop.float(WindowId(9), at(0, 0)));
}

#[test]
fn closing_a_floating_window_gives_the_focus_back_to_the_one_before() {
    let mut desktop = with_windows(2);
    desktop.float(WindowId(2), at(10, 10));
    assert!(desktop.close(WindowId(2)));
    assert_eq!(desktop.focused(), Some(WindowId(1)));
    assert!(!desktop.close(WindowId(2)));
}

#[test]
fn toggling_floats_the_focused_window_and_tiles_it_again() {
    let mut desktop = with_windows(2);
    desktop.toggle_floating(at(50, 50));
    assert_eq!(floating(&desktop), [2]);
    desktop.toggle_floating(at(0, 0));
    assert!(floating(&desktop).is_empty());
    assert_eq!(tree(&desktop), "H[1 2*]");
}

#[test]
fn the_focus_goes_between_tiled_and_floating() {
    let mut desktop = two_floating();
    desktop.toggle_focus();
    assert_eq!(desktop.focused(), Some(WindowId(1)));
    desktop.toggle_focus();
    assert_eq!(desktop.focused(), Some(WindowId(3)));
}

#[test]
fn directions_go_round_the_floating_windows() {
    let mut desktop = two_floating();
    desktop.focus_window(WindowId(1));
    desktop.focus_window(WindowId(2));
    assert_eq!(floating(&desktop), [3, 2]);
    assert!(desktop.focus(Direction::Right));
    assert_eq!(desktop.focused(), Some(WindowId(3)));
    assert!(desktop.focus(Direction::Left));
    assert_eq!(desktop.focused(), Some(WindowId(2)));
    desktop.close(WindowId(3));
    assert!(!desktop.focus(Direction::Right));
}

#[test]
fn a_floating_window_moves_in_steps() {
    let mut desktop = two_floating();
    for direction in [Direction::Right, Direction::Down, Direction::Down] {
        desktop.move_window(direction).unwrap();
    }
    assert_eq!(desktop.floating_area(WindowId(3)), Some(at(30, 40)));
    desktop.move_window(Direction::Left).unwrap();
    desktop.move_window(Direction::Up).unwrap();
    assert_eq!(desktop.floating_area(WindowId(3)), Some(at(20, 30)));
}

#[test]
fn floating_windows_are_seen_above_with_their_titles() {
    let scene = two_floating().place(SCREEN, 20);
    let seen: Vec<_> = scene
        .windows
        .iter()
        .map(|p| (p.window.0, p.floating, p.focused))
        .collect();
    assert_eq!(seen, [(1, false, false), (2, true, false), (3, true, true)]);
    let title = scene.titles.last().unwrap();
    let bar = Rect {
        height: 20,
        ..at(20, 20)
    };
    assert_eq!((title.area, title.floating), (bar, true));
    let body = Rect {
        y: 40,
        height: 80,
        ..at(20, 20)
    };
    assert_eq!(scene.windows.last().unwrap().area, body);
}

#[test]
fn a_window_of_unknown_size_has_no_title_yet() {
    let mut desktop = with_windows(1);
    desktop.float(WindowId(1), Rect::default());
    assert!(desktop.place(SCREEN, 20).titles.is_empty());
    desktop.keep_within(OutputId(0), SCREEN, 20);
    assert_eq!(desktop.floating_area(WindowId(1)), Some(Rect::default()));
}

#[test]
fn a_floating_window_is_kept_where_it_can_be_reached() {
    let mut desktop = two_floating();
    desktop.set_floating_area(WindowId(2), at(-900, -50));
    desktop.set_floating_area(WindowId(3), at(5000, 5000));
    desktop.keep_within(OutputId(0), SCREEN, 20);
    assert_eq!(desktop.floating_area(WindowId(2)), Some(at(-160, 0)));
    assert_eq!(desktop.floating_area(WindowId(3)), Some(at(960, 580)));
}

#[test]
fn only_what_the_screen_shows_is_brought_to_it() {
    let mut desktop = two_floating();
    desktop.add_output(OutputId(1));
    let right = Rect { x: 1000, ..SCREEN };
    desktop.keep_within(OutputId(1), right, 20);
    assert_eq!(desktop.floating_area(WindowId(3)), Some(at(20, 20)));
    desktop.keep_within(OutputId(9), right, 20);
    assert_eq!(desktop.floating_area(WindowId(3)), Some(at(20, 20)));
}

#[test]
fn a_floating_window_is_sent_to_another_workspace_floating() {
    let mut desktop = two_floating();
    desktop.send_to(number(2));
    desktop.show(number(2));
    assert_eq!(floating(&desktop), [3]);
    assert_eq!(desktop.floating_area(WindowId(3)), Some(at(20, 20)));
}

#[test]
fn floating_windows_count_towards_the_most_there_can_be() {
    let mut desktop = with_windows(MAX_WINDOWS as u64);
    desktop.float(WindowId(1), at(0, 0));
    assert_eq!(desktop.open(WindowId(999)), Err(Refused::TooManyWindows));
    assert_eq!(desktop.open(WindowId(1)), Err(Refused::AlreadyOpen));
}

#[test]
fn a_rectangle_is_centred_on_another() {
    assert_eq!(SCREEN.centred(200, 100), at(400, 250));
    assert_eq!(SCREEN.centred(2000, 900), SCREEN);
}
