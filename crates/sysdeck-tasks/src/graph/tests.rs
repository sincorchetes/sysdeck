use sysdeck_panel::palette;

use super::*;
use crate::meters::level;

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

fn rows(values: &[f64], width: usize, rows: usize) -> Vec<String> {
    lines(values, 100.0, width, rows, level)
        .iter()
        .map(text)
        .collect()
}

#[test]
fn a_full_reading_fills_its_whole_column() {
    // Left column all four dots (0x47), right column empty.
    assert_eq!(rows(&[100.0, 0.0], 1, 1), ["\u{2847}"]);
    // The other way round (0xB8), and both together (0xFF).
    assert_eq!(rows(&[0.0, 100.0], 1, 1), ["\u{28B8}"]);
    assert_eq!(rows(&[100.0, 100.0], 1, 1), ["\u{28FF}"]);
}

#[test]
fn a_reading_fills_from_the_bottom_up() {
    // One dot of four: only the bottom-left dot (0x40).
    assert_eq!(rows(&[25.0, 0.0], 1, 1), ["\u{2840}"]);
    // Two dots: the bottom two (0x44). Three: 0x46.
    assert_eq!(rows(&[50.0, 0.0], 1, 1), ["\u{2844}"]);
    assert_eq!(rows(&[75.0, 0.0], 1, 1), ["\u{2846}"]);
    // The right column fills from the bottom too.
    assert_eq!(rows(&[0.0, 25.0], 1, 1), ["\u{2880}"]);
}

#[test]
fn an_empty_reading_draws_nothing() {
    assert_eq!(rows(&[0.0, 0.0], 1, 1), ["\u{2800}"]);
}

#[test]
fn taller_graphs_fill_the_lower_rows_first() {
    // Two rows give eight dots; 50 % fills the bottom row and leaves the top empty.
    assert_eq!(rows(&[50.0, 50.0], 1, 2), ["\u{2800}", "\u{28FF}"]);
    // 75 % fills the bottom row and half of the top one (two bottom dots).
    assert_eq!(rows(&[75.0, 75.0], 1, 2), ["\u{28E4}", "\u{28FF}"]);
}

#[test]
fn the_newest_readings_are_at_the_right_and_old_ones_fall_off() {
    // Only two readings fit in one cell: the last two, here 0 then 100.
    assert_eq!(rows(&[100.0, 0.0, 0.0, 100.0], 1, 1), ["\u{28B8}"]);
}

#[test]
fn too_few_readings_leave_the_left_side_empty() {
    assert_eq!(rows(&[100.0], 2, 1), ["\u{2800}\u{28B8}"]);
}

#[test]
fn no_readings_draws_a_blank_graph_of_the_asked_size() {
    assert_eq!(rows(&[], 3, 2), ["\u{2800}\u{2800}\u{2800}"; 2]);
}

#[test]
fn readings_outside_the_range_are_clamped() {
    assert_eq!(rows(&[250.0, -5.0], 1, 1), ["\u{2847}"]);
}

#[test]
fn a_maximum_of_zero_draws_nothing_instead_of_dividing_by_it() {
    let out: Vec<String> = lines(&[5.0, 5.0], 0.0, 1, 1, level)
        .iter()
        .map(text)
        .collect();
    assert_eq!(out, ["\u{2800}"]);
}

#[test]
fn the_maximum_scales_the_readings() {
    let out: Vec<String> = lines(&[5.0, 0.0], 10.0, 1, 1, level)
        .iter()
        .map(text)
        .collect();
    assert_eq!(out, ["\u{2844}"]);
}

#[test]
fn a_cell_is_colored_by_the_taller_of_its_two_readings() {
    let color = |values: &[f64]| lines(values, 100.0, 1, 1, level)[0].spans[0].style.fg;
    assert_eq!(color(&[10.0, 0.0]), Some(palette::good()));
    assert_eq!(color(&[0.0, 10.0]), Some(palette::good()));
    assert_eq!(color(&[60.0, 0.0]), Some(palette::warn()));
    assert_eq!(color(&[0.0, 90.0]), Some(palette::bad()));
}

#[test]
fn the_given_paint_colors_the_cells() {
    let line = &lines(&[100.0, 0.0], 100.0, 1, 1, |_| palette::accent())[0];
    assert_eq!(line.spans[0].style.fg, Some(palette::accent()));
}
