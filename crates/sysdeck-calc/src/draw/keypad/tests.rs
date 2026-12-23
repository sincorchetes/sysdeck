#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};

use super::*;
use crate::DecimalMark;
use crate::keypad::{KEYS, key_of};
use crate::layout::layout;

pub(super) fn calculator() -> Calculator {
    Calculator::new(DecimalMark::Dot)
}

pub(super) fn type_in(calculator: &mut Calculator, text: &str) {
    text.chars().for_each(|c| calculator.type_char(c));
}

pub(super) fn render(calculator: &Calculator, ui: &mut Ui, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| crate::draw::draw(frame, frame.area(), calculator, ui))
        .unwrap();
    terminal.backend().buffer().clone()
}

pub(super) fn row(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol().to_owned())
        .collect::<String>()
        .trim_end()
        .to_owned()
}

pub(super) fn at(label: &str) -> usize {
    (0..KEYS)
        .find(|&index| key_of(index).unwrap().label == label)
        .unwrap()
}

/// The first cell of a key on a screen of 60 by 20, and the width it was given.
fn place(label: &str) -> (u16, u16, u16) {
    let area = layout(60, 20, View::Basic).keys[at(label)].area;
    (area.x, area.y, area.width)
}

#[test]
fn the_display_has_the_last_calculation_the_line_and_what_it_gives() {
    let mut calculator = calculator();
    type_in(&mut calculator, "6*7");
    calculator.submit();
    type_in(&mut calculator, "2+3");
    let buffer = render(&calculator, &mut Ui::default(), 60, 20);
    assert_eq!(row(&buffer, 0).trim_start(), "6*7 = 42");
    assert!(row(&buffer, 0).len() >= 59, "right aligned");
    assert_eq!(row(&buffer, 1), "> 2+3");
    assert!(row(&buffer, 2).ends_with("= 5"), "{}", row(&buffer, 2));
    assert!(row(&buffer, 2).len() >= 59, "right aligned");
}

#[test]
fn the_result_of_enter_stays_on_the_right_with_the_line_empty() {
    let mut calculator = calculator();
    type_in(&mut calculator, "2+3");
    calculator.submit();
    let buffer = render(&calculator, &mut Ui::default(), 60, 20);
    assert_eq!(row(&buffer, 1), ">");
    assert!(row(&buffer, 2).ends_with("= 5"));
}

#[test]
fn a_mistake_is_said_on_the_right_of_the_line_that_stays_to_be_mended() {
    let mut calculator = calculator();
    type_in(&mut calculator, "1/0");
    calculator.submit();
    let buffer = render(&calculator, &mut Ui::default(), 60, 20);
    assert_eq!(row(&buffer, 1), "> 1/0");
    assert!(row(&buffer, 2).contains("zero"), "{}", row(&buffer, 2));
}

#[test]
fn the_keys_are_where_the_layout_put_them() {
    let buffer = render(&calculator(), &mut Ui::default(), 60, 20);
    for (label, shown) in [
        ("C", "C"),
        ("7", "7"),
        ("÷", "÷"),
        ("mod", "mod"),
        ("⌫", "⌫"),
    ] {
        let (x, y, width) = place(label);
        let cells: String = (x..x + width)
            .map(|column| buffer[(column, y)].symbol().to_owned())
            .collect();
        assert_eq!(cells.trim(), shown, "{label}");
    }
    let rows: Vec<String> = [4, 6, 8, 10, 12].map(|y| row(&buffer, y)).into();
    for (shown, line) in [("C", 0), ("7", 1), ("4", 2), ("1", 3), ("0", 4)] {
        assert!(rows[line].trim_start().starts_with(shown), "{rows:?}");
    }
}

#[test]
fn a_key_is_drawn_inside_its_place_and_leaves_a_free_cell_on_its_right() {
    let buffer = render(&calculator(), &mut Ui::default(), 60, 20);
    let (x, y, width) = place("7");
    assert_eq!(buffer[(x, y)].bg, palette::surface());
    assert_eq!(buffer[(x + width - 2, y)].bg, palette::surface());
    assert_ne!(buffer[(x + width - 1, y)].bg, palette::surface());
    let (wide_x, wide_y, wide) = place("=");
    assert_eq!(wide, 18);
    assert_eq!(buffer[(wide_x + wide - 2, wide_y)].bg, palette::accent());
}

#[test]
fn the_keys_have_the_colors_of_what_they_are() {
    let buffer = render(&calculator(), &mut Ui::default(), 60, 20);
    for (label, color) in [
        ("7", palette::text()),
        ("+", palette::accent()),
        ("C", palette::warn()),
        ("⌫", palette::warn()),
    ] {
        let (x, y, _) = place(label);
        assert_eq!(buffer[(x, y)].fg, color, "{label}");
        assert_eq!(buffer[(x, y)].bg, palette::surface(), "{label}");
    }
    let (x, y, _) = place("=");
    assert_eq!(buffer[(x, y)].bg, palette::accent());
    assert_eq!(buffer[(x, y)].fg, palette::base());
}

#[test]
fn the_selected_key_is_inverted_only_while_the_keys_have_the_arrows() {
    let mut ui = Ui::default();
    ui.set_shown(true);
    ui.go(crate::keypad::select::Way::Down);
    let (x, y, _) = place("7");
    let buffer = render(&calculator(), &mut ui, 60, 20);
    assert_eq!(buffer[(x, y)].bg, palette::surface());
    ui.switch_zone();
    let buffer = render(&calculator(), &mut ui, 60, 20);
    assert_eq!(buffer[(x, y)].bg, palette::accent());
    assert_eq!(buffer[(x, y)].fg, palette::base());
    let (other_x, other_y, _) = place("8");
    assert_eq!(buffer[(other_x, other_y)].bg, palette::surface());
}

#[test]
fn the_key_that_was_pressed_is_lit_over_the_selected_one() {
    let mut ui = Ui::default();
    ui.set_shown(true);
    ui.switch_zone();
    ui.light(Some(0));
    let (x, y, _) = place("C");
    let buffer = render(&calculator(), &mut ui, 60, 20);
    assert_eq!(buffer[(x, y)].bg, palette::good());
    ui.light(Some(at("5")));
    let buffer = render(&calculator(), &mut ui, 60, 20);
    assert_eq!(buffer[(x, y)].bg, palette::accent());
    let (five_x, five_y, _) = place("5");
    assert_eq!(buffer[(five_x, five_y)].bg, palette::good());
}

#[test]
fn the_decimal_key_shows_the_mark_of_the_language() {
    let (x, y, width) = place(".");
    let comma = Calculator::new(DecimalMark::Comma);
    let buffer = render(&comma, &mut Ui::default(), 60, 20);
    let cells: String = (x..x + width)
        .map(|column| buffer[(column, y)].symbol().to_owned())
        .collect();
    assert_eq!(cells.trim(), ",");
}

#[test]
fn the_scientific_view_adds_the_status_and_the_bases_to_the_line_of_the_view() {
    let mut calculator = calculator();
    calculator.toggle_view();
    type_in(&mut calculator, "255");
    let buffer = render(&calculator, &mut Ui::default(), 100, 24);
    let status = row(&buffer, 3);
    assert!(status.contains("Scientific view"), "{status}");
    assert!(status.contains("Degrees"), "{status}");
    assert!(status.contains("hex"), "{status}");
    assert!(status.ends_with("F2: Basic"), "{status}");
    // The basic view has only the hint, on the right, to go to the other.
    let basic = render(&self::calculator(), &mut Ui::default(), 100, 24);
    assert_eq!(row(&basic, 3).trim_start(), "F2: Scientific");
}

#[test]
fn the_functions_are_listed_under_the_keys_only_where_the_scientific_block_does_not_fit() {
    let mut calculator = calculator();
    calculator.toggle_view();
    // Not even stacked: the basic keypad and, under it, the names of the functions.
    let narrow = render(&calculator, &mut Ui::default(), 40, 12);
    assert!(row(&narrow, 9).contains("sin"), "{}", row(&narrow, 9));
    // With the keys of the block there is no list.
    for (width, height) in [(100, 24), (40, 30)] {
        let keys = render(&calculator, &mut Ui::default(), width, height);
        for y in 0..height {
            assert!(
                !row(&keys, y).contains("sin cos tan"),
                "{width}x{height} {y}"
            );
        }
    }
}

#[test]
fn without_room_for_the_keys_it_is_the_text_and_says_so_to_the_ui() {
    let mut ui = Ui::default();
    let mut calculator = calculator();
    type_in(&mut calculator, "2+3");
    let buffer = render(&calculator, &mut ui, 50, 8);
    assert_eq!(row(&buffer, 0), "> 2+3");
    assert_eq!(row(&buffer, 1), "= 5");
    assert!(!ui.on_keypad());
    render(&calculator, &mut ui, 60, 20);
    ui.switch_zone();
    assert!(ui.on_keypad());
    render(&calculator, &mut ui, 29, 20);
    assert!(!ui.on_keypad());
}

#[test]
fn nothing_is_drawn_outside_the_area_it_is_given() {
    let mut terminal = Terminal::new(TestBackend::new(70, 30)).unwrap();
    let area = Rect::new(5, 3, 40, 14);
    let mut calculator = calculator();
    type_in(&mut calculator, "12*12");
    let mut ui = Ui::default();
    terminal
        .draw(|frame| crate::draw::draw(frame, area, &calculator, &mut ui))
        .unwrap();
    let buffer = terminal.backend().buffer();
    for y in 0..30 {
        for x in 0..70 {
            if !area.contains((x, y).into()) {
                assert_eq!(buffer[(x, y)].symbol(), " ", "{x},{y}");
                assert_eq!(buffer[(x, y)].bg, Color::Reset, "{x},{y}");
            }
        }
    }
}

#[test]
fn any_size_is_drawn_without_a_panic() {
    for (width, height) in [
        (0, 0),
        (1, 1),
        (29, 9),
        (30, 9),
        (30, 13),
        (31, 40),
        (200, 60),
    ] {
        let mut calculator = calculator();
        calculator.toggle_view();
        type_in(&mut calculator, "1+1");
        render(&calculator, &mut Ui::default(), width, height);
    }
}

#[test]
fn the_keys_of_the_scientific_block_have_their_colors_though_nothing_draws_them_yet() {
    use crate::keypad::SCIENCE;
    let ui = Ui::default();
    let function = style_of(&SCIENCE[0], &ui, usize::MAX);
    assert_eq!(function.fg, Some(palette::accent()));
    assert_eq!(function.bg, Some(palette::surface()));
    let mode = style_of(&SCIENCE[15], &ui, usize::MAX);
    assert_eq!(mode.fg, Some(palette::muted()));
    assert_eq!(mode.bg, Some(palette::surface()));
}
