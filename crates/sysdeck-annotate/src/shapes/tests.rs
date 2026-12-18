use super::*;
use crate::testing::{RED, blank, drawn};

fn style(width: u32) -> Style {
    Style { color: RED, width }
}

fn at(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

fn picture(width: u32, height: u32, draw: impl FnOnce(&mut Surface)) -> Vec<String> {
    let mut pixels = blank(width, height);
    draw(&mut Surface::new(&mut pixels, width, height).unwrap());
    drawn(&mut pixels, width, height)
}

#[test]
fn a_rectangle_is_an_outline_or_filled_whichever_corners_come_first() {
    let outline = ["#####", "#...#", "#...#", "#####", "....."];
    let filled = ["#####", "#####", "#####", "#####", "....."];
    for (from, to) in [((0, 0), (4, 3)), ((4, 3), (0, 0)), ((4, 0), (0, 3))] {
        let (from, to) = (at(from.0, from.1), at(to.0, to.1));
        assert_eq!(
            picture(5, 5, |s| rectangle(s, from, to, style(1), false)),
            outline
        );
        assert_eq!(
            picture(5, 5, |s| rectangle(s, from, to, style(1), true)),
            filled
        );
    }
}

#[test]
fn the_outline_of_a_rectangle_is_as_thick_as_asked_and_never_a_hole_too_small() {
    let thick = picture(8, 8, |s| rectangle(s, at(0, 0), at(7, 7), style(2), false));
    assert_eq!(
        thick,
        [
            "########", "########", "##....##", "##....##", "##....##", "##....##", "########",
            "########"
        ]
    );
    // Two lines of 3 would leave nothing between them: it is all painted.
    let small = picture(5, 5, |s| rectangle(s, at(0, 0), at(4, 4), style(3), false));
    assert_eq!(small, ["#####"; 5]);
    // Tall and narrow as well.
    let narrow = picture(4, 9, |s| rectangle(s, at(0, 0), at(3, 8), style(2), false));
    assert_eq!(narrow, ["####"; 9]);
    // Wide and short.
    let short = picture(9, 3, |s| rectangle(s, at(0, 0), at(8, 2), style(2), false));
    assert_eq!(short, ["#########"; 3]);
}

#[test]
fn a_filled_ellipse_is_round() {
    let all = picture(9, 5, |s| ellipse(s, at(0, 0), at(8, 4), style(1), true));
    assert_eq!(
        all,
        [
            "....#....",
            ".#######.",
            "#########",
            ".#######.",
            "....#...."
        ]
    );
    assert_eq!(
        picture(9, 5, |s| ellipse(s, at(8, 4), at(0, 0), style(1), true)),
        all
    );
}

#[test]
fn a_flat_ellipse_is_a_line() {
    let flat = picture(7, 3, |s| ellipse(s, at(0, 1), at(6, 1), style(1), true));
    assert_eq!(flat, [".......", "#######", "......."]);
}

#[test]
fn an_ellipse_outline_leaves_the_middle_alone() {
    let rows = picture(21, 13, |s| {
        ellipse(s, at(0, 0), at(20, 12), style(1), false)
    });
    let on = |x: usize, y: usize| rows[y].as_bytes()[x] == b'#';
    assert!(on(0, 6) && on(20, 6) && on(10, 0) && on(10, 12));
    assert!(!on(10, 6) && !on(5, 6) && !on(0, 0) && !on(20, 12));
    // Closed: every row has something on it.
    assert!(rows.iter().all(|row| row.contains('#')));
    // Thicker takes more.
    let thick = picture(21, 13, |s| {
        ellipse(s, at(0, 0), at(20, 12), style(3), false)
    });
    let count = |rows: &[String]| {
        rows.iter()
            .flat_map(|r| r.chars())
            .filter(|c| *c == '#')
            .count()
    };
    assert!(count(&thick) > count(&rows));
}

#[test]
fn an_ellipse_outline_is_a_line_wide_ring() {
    let thin = picture(11, 7, |s| ellipse(s, at(0, 0), at(10, 6), style(1), false));
    assert_eq!(
        thin,
        [
            ".....#.....",
            ".####.####.",
            "##.......##",
            "#.........#",
            "##.......##",
            ".####.####.",
            ".....#....."
        ]
    );
    let thick = picture(11, 7, |s| ellipse(s, at(0, 0), at(10, 6), style(2), false));
    assert_eq!(
        thick,
        [
            ".....#.....",
            ".#########.",
            "#####.#####",
            "##.......##",
            "#####.#####",
            ".#########.",
            ".....#....."
        ]
    );
    let flat = picture(7, 3, |s| ellipse(s, at(0, 1), at(6, 1), style(1), false));
    assert_eq!(flat, [".......", "#######", "......."]);
    // Too thick to leave a hole.
    let shut = picture(11, 7, |s| ellipse(s, at(0, 0), at(10, 6), style(4), false));
    let filled = picture(11, 7, |s| ellipse(s, at(0, 0), at(10, 6), style(1), true));
    assert_eq!(shut, filled);
    // A ring as wide as the reach of the ellipse has no hole either, across or down.
    for (corner, width) in [((10, 10), 5), ((16, 6), 3), ((6, 16), 3)] {
        let to = at(corner.0, corner.1);
        let (w, h) = (corner.0 as u32 + 1, corner.1 as u32 + 1);
        let ring = picture(w, h, |s| ellipse(s, at(0, 0), to, style(width), false));
        let whole = picture(w, h, |s| ellipse(s, at(0, 0), to, style(1), true));
        assert_eq!(ring, whole);
    }
}

#[test]
fn an_ellipse_outside_the_picture_is_cut_not_looped() {
    let rows = picture(4, 4, |s| {
        ellipse(s, at(-1000, -1000), at(1000, 1000), style(1), true);
    });
    assert_eq!(rows, ["####"; 4]);
}

#[test]
fn an_arrow_has_a_head_where_it_ends() {
    let rows = picture(31, 31, |s| arrow(s, at(1, 15), at(29, 15), style(1)));
    let on = |x: usize, y: usize| rows[y].as_bytes()[x] == b'#';
    assert!((1..=29).all(|x| on(x, 15)));
    // The wings go back from the tip, up and down, and not forward.
    assert!(on(25, 13) && on(25, 17));
    assert!(rows[9].contains('#') && rows[21].contains('#'));
    assert!(!on(5, 12) && !on(5, 18));
    assert!(rows[0].chars().all(|c| c == '.'));
}

#[test]
fn the_head_of_an_arrow_is_never_longer_than_the_arrow() {
    let rows = picture(9, 9, |s| arrow(s, at(4, 4), at(5, 4), style(1)));
    let count = rows
        .iter()
        .flat_map(|r| r.chars())
        .filter(|c| *c == '#')
        .count();
    assert!((2..=6).contains(&count), "{rows:?}");
}

#[test]
fn an_arrow_of_no_length_is_one_dot() {
    let rows = picture(5, 5, |s| arrow(s, at(2, 2), at(2, 2), style(1)));
    assert_eq!(rows[2], "..#..");
    let count = rows
        .iter()
        .flat_map(|r| r.chars())
        .filter(|c| *c == '#')
        .count();
    assert_eq!(count, 1);
}

#[test]
fn a_thicker_arrow_has_a_longer_head() {
    let height_of = |width: u32| {
        let rows = picture(61, 41, |s| arrow(s, at(1, 20), at(59, 20), style(width)));
        rows.iter().filter(|row| row.contains('#')).count()
    };
    assert!(height_of(4) > height_of(1) + 6);
}

#[test]
fn free_hand_follows_its_points() {
    assert_eq!(
        picture(5, 3, |s| free(s, &[at(0, 0), at(2, 0), at(2, 2)], style(1))),
        ["###..", "..#..", "..#.."]
    );
    assert_eq!(
        picture(3, 3, |s| free(s, &[at(1, 1)], style(1))),
        ["...", ".#.", "..."]
    );
    assert_eq!(picture(3, 3, |s| free(s, &[], style(1))), ["..."; 3]);
}

#[test]
fn the_wings_of_an_arrow_end_where_the_width_says() {
    let rows = picture(41, 31, |s| arrow(s, at(1, 15), at(29, 15), style(2)));
    let upper = &rows[..14];
    let first = upper.iter().position(|row| row.contains('#')).unwrap();
    let left = upper.iter().filter_map(|row| row.find('#')).min().unwrap();
    // The tip is 18 away at half a radian from the line, with a dot of three around it.
    assert_eq!((left, first), (12, 5));
    let last = rows[17..]
        .iter()
        .rposition(|row| row.contains('#'))
        .unwrap()
        + 17;
    assert_eq!(last, 25);
}

#[test]
fn the_wings_of_a_slanted_arrow_go_back_along_it() {
    let rows = picture(41, 41, |s| arrow(s, at(5, 5), at(30, 25), style(1)));
    let on = |x: usize, y: usize| rows[y].as_bytes()[x] == b'#';
    // The tips are 14 back at half a radian to each side of the way it points.
    assert!(on(25, 12) && on(16, 23));
    assert!(!on(35, 38) && !on(35, 32));
}

#[test]
fn an_outline_has_a_hole_from_the_first_size_that_has_room() {
    let square = picture(9, 9, |s| rectangle(s, at(0, 0), at(4, 4), style(2), false));
    assert_eq!(square[2], "##.##....");
    assert_eq!(square[1], "#####....");
    let tall = picture(9, 9, |s| rectangle(s, at(0, 0), at(4, 8), style(2), false));
    assert_eq!(tall[4], "##.##....");
    let wide = picture(9, 9, |s| rectangle(s, at(0, 0), at(8, 4), style(2), false));
    assert_eq!(wide[2], "##.....##");
    // Four across the lines of two leave no hole.
    let shut = picture(9, 9, |s| rectangle(s, at(0, 0), at(8, 3), style(2), false));
    assert_eq!(shut[1], "#########");
    assert_eq!(shut[2], "#########");
    let shut = picture(9, 9, |s| rectangle(s, at(0, 0), at(3, 8), style(2), false));
    assert_eq!(shut[4], "####.....");
}

#[test]
fn a_rectangle_narrower_than_its_lines_stays_inside_its_corners() {
    let narrow = picture(12, 12, |s| {
        rectangle(s, at(2, 0), at(3, 11), style(4), false)
    });
    assert_eq!(narrow[5], "..##........");
    let short = picture(12, 12, |s| {
        rectangle(s, at(0, 2), at(11, 3), style(4), false)
    });
    assert!(short[1].chars().all(|c| c == '.'));
    assert!(short[4].chars().all(|c| c == '.'));
    assert_eq!(short[2], "############");
}
