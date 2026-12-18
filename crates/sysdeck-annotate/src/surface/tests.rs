use super::*;

use crate::testing::{RED, blank, drawn};

#[test]
fn the_pixels_must_be_the_size_of_the_picture() {
    assert!(Surface::new(&mut [0; 16], 2, 2).is_some());
    assert!(Surface::new(&mut [0; 15], 2, 2).is_none());
    assert!(Surface::new(&mut [0; 17], 2, 2).is_none());
    assert!(Surface::new(&mut [0; 0], u32::MAX, u32::MAX).is_none());
    let mut pixels = [0; 24];
    let surface = Surface::new(&mut pixels, 3, 2).unwrap();
    assert_eq!((surface.width(), surface.height()), (3, 2));
    let mut surface = surface;
    surface.bytes()[0] = 7;
    assert_eq!(surface.bytes().len(), 24);
    assert_eq!(surface.pixel(0, 0), Some([7, 0, 0, 0]));
}

#[test]
fn a_pixel_is_blue_green_red_and_opaque() {
    let mut pixels = blank(2, 2);
    let mut surface = Surface::new(&mut pixels, 2, 2).unwrap();
    surface.fill((1, 0), (1, 0), [1, 2, 3]);
    assert_eq!(surface.pixel(1, 0), Some([3, 2, 1, 255]));
    assert_eq!(surface.pixel(0, 0), Some([0; 4]));
    assert_eq!(surface.pixel(2, 0), None);
    assert_eq!(surface.pixel(0, 2), None);
    assert_eq!(surface.pixel(-1, 0), None);
    assert_eq!(surface.pixel(0, -1), None);
}

#[test]
fn setting_outside_does_nothing() {
    let mut pixels = blank(2, 2);
    let mut surface = Surface::new(&mut pixels, 2, 2).unwrap();
    surface.set(2, 0, [9; 4]);
    surface.set(0, 2, [9; 4]);
    surface.set(1, 1, [9; 4]);
    assert!(pixels.iter().filter(|byte| **byte == 9).count() == 4);
}

#[test]
fn a_rectangle_is_cut_by_the_picture() {
    let mut pixels = blank(5, 4);
    let mut surface = Surface::new(&mut pixels, 5, 4).unwrap();
    surface.fill((-3, 1), (2, 9), RED);
    assert_eq!(
        drawn(&mut pixels, 5, 4),
        [".....", "###..", "###..", "###.."]
    );
    let mut pixels = blank(5, 4);
    let mut surface = Surface::new(&mut pixels, 5, 4).unwrap();
    surface.fill((3, -2), (40, 0), RED);
    surface.fill((4, 3), (1, 3), RED);
    assert_eq!(
        drawn(&mut pixels, 5, 4),
        ["...##", ".....", ".....", "....."]
    );
}

#[test]
fn a_dot_is_round() {
    let mut pixels = blank(7, 7);
    Surface::new(&mut pixels, 7, 7)
        .unwrap()
        .dot(Point::new(3, 3), 5, RED);
    assert_eq!(
        drawn(&mut pixels, 7, 7),
        [
            ".......", "..###..", ".#####.", ".#####.", ".#####.", "..###..", "......."
        ]
    );
    let mut pixels = blank(3, 3);
    Surface::new(&mut pixels, 3, 3)
        .unwrap()
        .dot(Point::new(1, 1), 1, RED);
    assert_eq!(drawn(&mut pixels, 3, 3), ["...", ".#.", "..."]);
}

#[test]
fn a_line_goes_from_one_end_to_the_other_both_ways() {
    for (from, to) in [((0, 0), (4, 0)), ((4, 0), (0, 0))] {
        let mut pixels = blank(5, 3);
        Surface::new(&mut pixels, 5, 3).unwrap().line(
            Point::new(from.0, from.1),
            Point::new(to.0, to.1),
            1,
            RED,
        );
        assert_eq!(drawn(&mut pixels, 5, 3), ["#####", ".....", "....."]);
    }
    let mut pixels = blank(4, 4);
    Surface::new(&mut pixels, 4, 4)
        .unwrap()
        .line(Point::new(3, 0), Point::new(0, 3), 1, RED);
    assert_eq!(drawn(&mut pixels, 4, 4), ["...#", "..#.", ".#..", "#..."]);
    let mut pixels = blank(3, 5);
    Surface::new(&mut pixels, 3, 5)
        .unwrap()
        .line(Point::new(1, 4), Point::new(1, 0), 1, RED);
    assert_eq!(
        drawn(&mut pixels, 3, 5),
        [".#.", ".#.", ".#.", ".#.", ".#."]
    );
}

#[test]
fn a_shallow_line_steps_one_row_in_the_middle() {
    let mut pixels = blank(6, 2);
    Surface::new(&mut pixels, 6, 2)
        .unwrap()
        .line(Point::new(0, 0), Point::new(5, 1), 1, RED);
    assert_eq!(drawn(&mut pixels, 6, 2), ["###...", "...###"]);
}

#[test]
fn a_thick_line_is_as_thick_as_it_is_asked() {
    let mut pixels = blank(9, 5);
    Surface::new(&mut pixels, 9, 5)
        .unwrap()
        .line(Point::new(1, 2), Point::new(7, 2), 3, RED);
    let rows = drawn(&mut pixels, 9, 5);
    assert_eq!(rows[0], ".........");
    assert_eq!(rows[1], "#########");
    assert_eq!(rows[2], "#########");
    assert_eq!(rows[3], "#########");
    assert_eq!(rows[4], ".........");
}

#[test]
fn a_line_that_is_too_long_is_not_drawn() {
    let mut pixels = blank(2, 2);
    let mut surface = Surface::new(&mut pixels, 2, 2).unwrap();
    surface.line(Point::new(0, 0), Point::new(40_000, 0), 1, RED);
    surface.line(Point::new(0, 0), Point::new(0, -40_000), 1, RED);
    assert!(pixels.iter().all(|byte| *byte == 0));
}

#[test]
fn the_longest_line_is_drawn_and_one_more_step_is_not() {
    let mut pixels = blank(2, 2);
    let mut surface = Surface::new(&mut pixels, 2, 2).unwrap();
    surface.line(Point::new(0, 0), Point::new(LONGEST_LINE as i32, 0), 1, RED);
    assert_eq!(surface.pixel(0, 0), Some([0, 0, 255, 255]));
    let mut pixels = blank(2, 2);
    let mut surface = Surface::new(&mut pixels, 2, 2).unwrap();
    surface.line(
        Point::new(0, 0),
        Point::new(LONGEST_LINE as i32 + 1, 0),
        1,
        RED,
    );
    assert_eq!(surface.pixel(0, 0), Some([0; 4]));
}
