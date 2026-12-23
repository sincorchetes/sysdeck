#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use ratatui::buffer::Buffer;

use super::tests::{at, calculator, render, row, type_in};
use super::*;
use crate::layout::layout;

/// The first cell of a key of the scientific view in an area, and the width it was given.
fn science_place(width: u16, height: u16, label: &str) -> (u16, u16, u16) {
    let area = layout(width, height, View::Scientific).keys[at(label)].area;
    (area.x, area.y, area.width)
}

fn text_of(buffer: &Buffer, (x, y, width): (u16, u16, u16)) -> String {
    (x..x + width)
        .map(|column| buffer[(column, y)].symbol().to_owned())
        .collect::<String>()
        .trim()
        .to_owned()
}

#[test]
fn side_by_side_the_two_blocks_are_drawn_on_the_same_rows() {
    let mut calculator = calculator();
    calculator.toggle_view();
    let buffer = render(&calculator, &mut Ui::default(), 100, 24);
    for (science, basic) in [("sin", "C"), ("atan", "7"), ("cbrt", "4"), ("DEG", "1")] {
        let (s, b) = (
            science_place(100, 24, science),
            science_place(100, 24, basic),
        );
        assert_eq!(s.1, b.1, "{science}");
        assert_eq!(text_of(&buffer, s), science);
        assert_eq!(text_of(&buffer, b), basic);
    }
    for label in ["asin", "sqrt", "π", "e", "mem", "M+", "M−", "MC", "Sci"] {
        assert_eq!(text_of(&buffer, science_place(100, 24, label)), label);
    }
}

#[test]
fn one_over_the_other_the_scientific_rows_are_above_the_basic_ones() {
    let mut calculator = calculator();
    calculator.toggle_view();
    let buffer = render(&calculator, &mut Ui::default(), 40, 30);
    let (sin, clear) = (science_place(40, 30, "sin"), science_place(40, 30, "C"));
    assert!(sin.1 < clear.1);
    assert_eq!(text_of(&buffer, sin), "sin");
    assert_eq!(text_of(&buffer, clear), "C");
    assert_eq!(text_of(&buffer, science_place(40, 30, "Sci")), "Sci");
    // Where the basic block was it is not any more under the first scientific row.
    assert!(row(&buffer, sin.1).contains("cos"));
}

#[test]
fn the_angle_key_says_the_unit_that_is_in_use() {
    let mut calculator = calculator();
    calculator.toggle_view();
    for unit in ["DEG", "RAD", "GRD", "DEG"] {
        let buffer = render(&calculator, &mut Ui::default(), 100, 24);
        assert_eq!(text_of(&buffer, science_place(100, 24, "DEG")), unit);
        calculator.cycle_angle();
    }
}

#[test]
fn the_functions_and_the_keys_of_state_have_their_colors_when_they_are_drawn() {
    let mut calculator = calculator();
    calculator.toggle_view();
    let buffer = render(&calculator, &mut Ui::default(), 100, 24);
    let (x, y, _) = science_place(100, 24, "sin");
    assert_eq!(buffer[(x, y)].fg, palette::accent());
    assert_eq!(buffer[(x, y)].bg, palette::surface());
    for label in ["DEG", "M+", "MC", "Sci"] {
        let (x, y, _) = science_place(100, 24, label);
        assert_eq!(buffer[(x, y)].fg, palette::muted(), "{label}");
        assert_eq!(buffer[(x, y)].bg, palette::surface(), "{label}");
    }
}

#[test]
fn a_selected_key_of_the_scientific_block_is_inverted() {
    let mut calculator = calculator();
    calculator.toggle_view();
    let mut ui = Ui::default();
    ui.set_shown(true);
    ui.switch_zone();
    ui.select(at("sqrt"));
    let buffer = render(&calculator, &mut ui, 100, 24);
    let (x, y, _) = science_place(100, 24, "sqrt");
    assert_eq!(buffer[(x, y)].bg, palette::accent());
    let (other_x, other_y, _) = science_place(100, 24, "cbrt");
    assert_eq!(buffer[(other_x, other_y)].bg, palette::surface());
}

#[test]
fn the_hint_of_the_view_never_runs_into_the_status_or_the_messages_at_the_least_width() {
    let mut calculator = calculator();
    calculator.toggle_view();
    type_in(&mut calculator, "1/0");
    calculator.submit();
    let buffer = render(&calculator, &mut Ui::default(), 30, 20);
    // The mistake is on the line of the answer, and the hint on the line below it, whole.
    assert!(row(&buffer, 2).contains("zero"), "{}", row(&buffer, 2));
    let line = row(&buffer, 3);
    assert!(line.ends_with("F2: Basic"), "{line}");
    assert!(line.chars().count() <= 30, "{line}");
    // The status is cut before the hint, with a free cell between them.
    let cell = |x: u16| buffer[(x, 3)].symbol().to_owned();
    assert_eq!(cell(30 - 9 - 1), " ");
    assert!(line.starts_with("Scientific"), "{line}");
    // The copied message is on its line too.
    let mut copied = self::calculator();
    type_in(&mut copied, "6*7");
    copied.copy();
    let buffer = render(&copied, &mut Ui::default(), 30, 20);
    assert!(row(&buffer, 2).contains("Copied: 42"));
    assert!(row(&buffer, 3).ends_with("F2: Scientific"));
}
