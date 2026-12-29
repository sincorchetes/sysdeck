mod support;

use sysdeck_grid::{BACKGROUND, FOREGROUND, indexed};

use super::*;
use support::{CELL, Picture, SURFACE, parser, rows, whole};

#[test]
fn the_first_draw_paints_everything_and_the_background_is_the_one_of_the_grid() {
    let mut picture = Picture::new();
    let screen = parser(b"");
    assert_eq!(picture.draw(&screen, None), [whole()]);
    for (x, y) in [(0, 0), (SURFACE.0 - 1, SURFACE.1 - 1), (77, 33)] {
        assert_eq!(picture.at(x, y), BACKGROUND);
    }
}

#[test]
fn a_screen_that_did_not_change_paints_nothing() {
    let mut picture = Picture::new();
    let screen = parser(b"one\r\ntwo");
    picture.draw(&screen, Some((0, 0)));
    let before = picture.pixels.clone();
    assert_eq!(picture.draw(&screen, Some((0, 0))), []);
    assert_eq!(picture.pixels, before);
}

#[test]
fn only_the_row_that_changed_is_painted() {
    let mut picture = Picture::new();
    let mut screen = parser(b"one\r\ntwo\r\nthree");
    picture.draw(&screen, None);
    screen.process(b"\x1b[3;1Hx");
    assert_eq!(picture.draw(&screen, None), [rows(2, 1)]);
}

#[test]
fn rows_that_changed_apart_are_told_apart_and_rows_together_are_one() {
    let mut picture = Picture::new();
    let mut screen = parser(b"a\r\nb\r\nc\r\nd");
    picture.draw(&screen, None);
    screen.process(b"\x1b[1;1Hx\x1b[2;1Hx\x1b[4;1Hx");
    assert_eq!(picture.draw(&screen, None), [rows(0, 2), rows(3, 1)]);
}

#[test]
fn a_cell_with_a_background_fills_its_cell_and_a_pixel_more() {
    let mut picture = Picture::new();
    picture.draw(&parser(b" \x1b[41m \x1b[0m"), None);
    let red = indexed(1);
    // The cell is the second: columns 8 to 15, and the seam at 16.
    assert_eq!(picture.at(7, 5), BACKGROUND);
    assert_eq!(
        [picture.at(8, 0), picture.at(15, 15), picture.at(16, 5)],
        [red; 3]
    );
    assert_eq!(picture.at(17, 5), BACKGROUND);
}

#[test]
fn an_underline_is_the_second_line_from_the_bottom_of_its_cell() {
    let mut picture = Picture::new();
    picture.draw(&parser(b"\x1b[4m \x1b[0m"), None);
    assert_eq!(picture.at(0, 14), FOREGROUND);
    assert_eq!(picture.at(7, 14), FOREGROUND);
    assert_eq!(picture.at(8, 14), BACKGROUND);
    assert_eq!([picture.at(3, 13), picture.at(3, 15)], [BACKGROUND; 2]);
}

#[test]
fn a_line_of_a_box_reaches_both_edges_of_its_cell_and_nothing_else_is_drawn() {
    let mut picture = Picture::new();
    picture.draw(&parser("─".as_bytes()), None);
    assert_eq!([picture.at(0, 7), picture.at(7, 7)], [FOREGROUND; 2]);
    assert_eq!(
        [picture.at(3, 6), picture.at(3, 8), picture.at(3, 0)],
        [BACKGROUND; 3]
    );
}

#[test]
fn an_arm_of_a_box_stops_at_the_middle_of_its_cell() {
    let mut picture = Picture::new();
    picture.draw(&parser("┐".as_bytes()), None);
    // The left arm and the down one: columns 0 to 3 across, then the one at 3 going down.
    assert_eq!(
        [picture.at(0, 7), picture.at(3, 7), picture.at(3, 15)],
        [FOREGROUND; 3]
    );
    assert_eq!(
        [picture.at(4, 7), picture.at(3, 6), picture.at(2, 8)],
        [BACKGROUND; 3]
    );
}

/// Whether the machine has a font. A build that says it gave one (`SYSDECK_TESTS_NEED_FONT`, as
/// `nix/tests/softwindow.nix` does) fails if there is none, instead of passing with the text unchecked.
fn there_is_a_font() -> bool {
    let found = Writer::monospace().line("M", 12.0).width() >= 1.0;
    assert!(
        found || std::env::var_os("SYSDECK_TESTS_NEED_FONT").is_none(),
        "the build said it had a font and the machine has none"
    );
    found
}

#[test]
fn a_letter_leaves_ink_in_its_cell_and_in_no_other() {
    if !there_is_a_font() {
        return;
    }
    let mut picture = Picture::new();
    picture.draw(&parser(b" W"), None);
    let ink = |first: u32| {
        let cells = (first..first + CELL.width).flat_map(|x| (0..CELL.height).map(move |y| (x, y)));
        cells
            .filter(|(x, y)| picture.at(*x, *y) != BACKGROUND)
            .count()
    };
    assert!(ink(8) > 8, "the letter has some ink");
    assert_eq!((ink(0), ink(16)), (0, 0));
}

#[test]
fn text_is_drawn_in_the_color_of_its_cell_and_bold_is_not_lost() {
    if !there_is_a_font() {
        return;
    }
    let mut picture = Picture::new();
    picture.draw(&parser(b"\x1b[32mW\x1b[1mW"), None);
    let green = indexed(2);
    let inked = |first: u32| {
        let cells = (first..first + CELL.width).flat_map(|x| (0..CELL.height).map(move |y| (x, y)));
        cells.filter(|(x, y)| picture.at(*x, *y) == green).count()
    };
    assert!(inked(0) > 0 && inked(8) > 0);
}

#[test]
fn the_width_of_a_cell_is_that_of_an_m_or_a_share_of_the_size() {
    assert_eq!(width_of(0.0, 10.0), 6);
    assert_eq!(width_of(0.9, 10.0), 6);
    assert_eq!(width_of(1.0, 10.0), 1);
    assert_eq!(width_of(7.4, 10.0), 7);
    assert_eq!(width_of(7.6, 10.0), 8);
    assert_eq!(width_of(0.0, 0.1), 1);
}

#[test]
fn a_block_fills_its_share_of_the_cell() {
    let mut picture = Picture::new();
    picture.draw(&parser("▄".as_bytes()), None);
    assert_eq!([picture.at(0, 8), picture.at(7, 15)], [FOREGROUND; 2]);
    assert_eq!(picture.at(0, 7), BACKGROUND);
}

#[test]
fn the_cursor_is_three_lines_at_the_bottom_of_its_cell() {
    let mut picture = Picture::new();
    let screen = parser(b"");
    picture.draw(&screen, Some((1, 2)));
    let (left, top) = (2 * CELL.width, CELL.height);
    assert_eq!(picture.at(left, top + 13), FOREGROUND);
    assert_eq!(picture.at(left + 7, top + 15), FOREGROUND);
    assert_eq!(picture.at(left, top + 12), BACKGROUND);
    assert_eq!(picture.at(left + 8, top + 13), BACKGROUND);
}

#[test]
fn a_cursor_that_moves_paints_the_row_it_left_and_the_row_it_came_to() {
    let mut picture = Picture::new();
    let screen = parser(b"");
    picture.draw(&screen, Some((0, 0)));
    assert_eq!(
        picture.draw(&screen, Some((2, 5))),
        [rows(0, 1), rows(2, 1)]
    );
    assert_eq!(picture.at(0, 14), BACKGROUND, "the old cursor is gone");
    assert_eq!(picture.draw(&screen, Some((2, 6))), [rows(2, 1)]);
    assert_eq!(picture.draw(&screen, None), [rows(2, 1)]);
}

#[test]
fn a_surface_of_another_size_is_painted_again_from_the_start() {
    let mut picture = Picture::new();
    let screen = parser(b"x");
    picture.draw(&screen, None);
    let mut canvas = Canvas::new(&mut picture.pixels, SURFACE.0);
    let again = picture.soft.draw(
        &mut canvas,
        (SURFACE.0, SURFACE.1 + 1),
        screen.screen(),
        None,
    );
    assert_eq!(again, [whole()]);
}

#[test]
fn a_row_that_is_not_in_the_surface_is_cut_and_not_a_panic() {
    let mut picture = Picture::new();
    let screen = parser(b"x\r\n\r\n\r\nlast");
    let mut small = vec![0u8; (SURFACE.0 * CELL.height * 4) as usize];
    let mut canvas = Canvas::new(&mut small, SURFACE.0);
    let told = picture
        .soft
        .draw(&mut canvas, (SURFACE.0, CELL.height), screen.screen(), None);
    assert_eq!(told, [whole()]);
}

#[test]
fn text_stays_in_its_row() {
    let mut picture = Picture::new();
    picture.draw(&parser(b"\r\ngggWWW"), None);
    for x in 0..SURFACE.0 {
        assert_eq!(picture.at(x, 0), BACKGROUND);
        assert_eq!(picture.at(x, 2 * CELL.height), BACKGROUND);
    }
}

#[test]
fn a_cell_is_a_line_and_a_half_tall_and_never_empty() {
    let mut writer = Writer::monospace();
    let cell = measure(&mut writer, 12.0);
    assert_eq!(cell.height, 17);
    assert!(cell.width >= 1);
}

#[test]
fn a_size_of_text_that_is_not_one_is_made_one() {
    let mut writer = Writer::monospace();
    for font in [0.0, -3.0, f32::NAN, f32::NEG_INFINITY] {
        assert_eq!(measure(&mut writer, font).height, 2, "{font}");
    }
    assert_eq!(measure(&mut writer, f32::INFINITY).height, 2);
    assert_eq!(measure(&mut writer, 1.0e9).height, 717);
    let mut picture = Picture::new();
    picture.soft = SoftGrid::with_cell(Writer::monospace(), f32::NAN, CELL);
    picture.draw(&parser(b"x"), None);
}

#[test]
fn the_number_of_cells_that_fit_is_whole_cells() {
    let picture = Picture::new();
    assert_eq!(picture.soft.fits((165, 70)), (20, 4));
    assert_eq!(picture.soft.fits((7, 15)), (0, 0));
    assert_eq!(
        picture.soft.fits((u32::MAX, u32::MAX)),
        (u16::MAX, u16::MAX)
    );
}

#[test]
fn rows_one_under_another_are_one_rectangle() {
    assert_eq!(joined(&[], 100, CELL), []);
    assert_eq!(joined(&[2], 100, CELL).len(), 1);
    let found = joined(&[1, 2, 3, 5], 100, CELL);
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].top, found[0].height), (16, 48));
    assert_eq!((found[1].top, found[1].height), (80, 16));
}
