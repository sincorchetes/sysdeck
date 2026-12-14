use super::*;

const A: OutputId = OutputId(1);
const B: OutputId = OutputId(2);
const C: OutputId = OutputId(3);

fn area(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn the_arrow_goes_to_the_screen_on_that_side() {
    let screens = [(A, area(0, 0, 100, 50)), (B, area(100, 0, 200, 120))];
    assert_eq!(neighbor(&screens, A, Direction::Right), Some(B));
    assert_eq!(neighbor(&screens, B, Direction::Left), Some(A));
    assert_eq!(neighbor(&screens, A, Direction::Left), None);
    assert_eq!(neighbor(&screens, A, Direction::Up), None);
    assert_eq!(neighbor(&screens, A, Direction::Down), None);
}

#[test]
fn a_screen_stacked_above_or_below_is_found() {
    let screens = [(A, area(0, 0, 100, 50)), (B, area(0, -80, 100, 80))];
    assert_eq!(neighbor(&screens, A, Direction::Up), Some(B));
    assert_eq!(neighbor(&screens, B, Direction::Down), Some(A));
}

#[test]
fn the_nearest_goes_first_and_the_one_that_faces_before_the_one_that_does_not() {
    // B is nearer, but lies below the row; C faces A.
    let screens = [
        (A, area(0, 0, 100, 50)),
        (B, area(100, 60, 100, 50)),
        (C, area(120, 0, 100, 50)),
    ];
    assert_eq!(neighbor(&screens, A, Direction::Right), Some(C));
    // With nothing that faces it, the one that lies that way is taken.
    assert_eq!(neighbor(&screens[..2], A, Direction::Right), Some(B));
    // Of two that face it, the nearer.
    let row = [
        (A, area(0, 0, 100, 50)),
        (B, area(300, 0, 100, 50)),
        (C, area(100, 0, 100, 50)),
    ];
    assert_eq!(neighbor(&row, A, Direction::Right), Some(C));
}

#[test]
fn a_screen_that_is_not_there_has_no_neighbor() {
    assert_eq!(neighbor(&[], A, Direction::Right), None);
    assert_eq!(
        neighbor(&[(B, area(0, 0, 1, 1))], A, Direction::Right),
        None
    );
}
