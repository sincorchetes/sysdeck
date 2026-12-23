use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::DecimalMark;

fn calculator() -> Calculator {
    Calculator::new(DecimalMark::Dot)
}

fn type_in(calculator: &mut Calculator, text: &str) {
    text.chars().for_each(|c| calculator.type_char(c));
}

fn rows(calculator: &Calculator, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| draw(frame, frame.area(), calculator))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect()
}

#[test]
fn an_empty_calculator_shows_the_prompt_and_the_operators() {
    let rows = rows(&calculator(), 70, 8);
    assert_eq!(rows.first().map(String::as_str), Some(">"));
    assert_eq!(rows.get(1).map(String::as_str), Some(""));
    assert!(
        rows.get(2).is_some_and(|row| row.contains("mod")),
        "{rows:?}"
    );
    assert!(rows.iter().all(|row| !row.contains("History")), "{rows:?}");
}

#[test]
fn what_is_typed_and_what_it_gives_are_below_each_other() {
    let mut calculator = calculator();
    type_in(&mut calculator, "2+3*4");
    let rows = rows(&calculator, 70, 8);
    assert_eq!(rows.first().map(String::as_str), Some("> 2+3*4"));
    assert_eq!(rows.get(1).map(String::as_str), Some("= 14"));
}

#[test]
fn the_result_of_enter_stays_below_the_empty_line_until_something_is_typed() {
    let mut calculator = calculator();
    type_in(&mut calculator, "2+3*4");
    calculator.submit();
    let rows = rows(&calculator, 70, 8);
    assert_eq!(rows.first().map(String::as_str), Some(">"));
    assert_eq!(rows.get(1).map(String::as_str), Some("= 14"));
    type_in(&mut calculator, "7");
    let rows = self::rows(&calculator, 70, 8);
    assert_eq!(rows.first().map(String::as_str), Some("> 7"));
    assert_eq!(rows.get(1).map(String::as_str), Some("= 7"));
}

#[test]
fn a_mistake_is_said_in_place_of_the_result() {
    let mut calculator = calculator();
    type_in(&mut calculator, "1/0");
    calculator.submit();
    let rows = rows(&calculator, 70, 8);
    assert_eq!(rows.first().map(String::as_str), Some("> 1/0"));
    let said = rows.get(1).unwrap();
    assert!(said.contains("zero"), "{said}");
}

#[test]
fn what_was_copied_is_said_once() {
    let mut calculator = calculator();
    type_in(&mut calculator, "6*7");
    calculator.copy();
    let rows = rows(&calculator, 70, 8);
    assert_eq!(rows.get(1).map(String::as_str), Some("Copied: 42"));
}

#[test]
fn the_history_is_listed_newest_first_with_its_title() {
    let mut calculator = calculator();
    for text in ["1+1", "2*3"] {
        type_in(&mut calculator, text);
        calculator.submit();
    }
    let rows = rows(&calculator, 70, 10);
    assert_eq!(rows.get(4).map(String::as_str), Some("History"));
    assert_eq!(rows.get(5).map(String::as_str), Some("  2*3  = 6"));
    assert_eq!(rows.get(6).map(String::as_str), Some("  1+1  = 2"));
}

#[test]
fn a_small_area_is_filled_to_the_edge_and_no_further() {
    let mut calculator = calculator();
    for n in 0..30 {
        type_in(&mut calculator, &format!("{n}+0"));
        calculator.submit();
    }
    let rows = rows(&calculator, 40, 9);
    assert_eq!(rows.len(), 9);
    assert_eq!(rows.get(8).map(String::as_str), Some("  26+0  = 26"));
    assert_eq!(lines(&calculator, 0).len(), 0);
    assert_eq!(lines(&calculator, 3).len(), 3);
    assert_eq!(lines(&calculator, 5).len(), 5);
}

#[test]
fn a_long_line_does_not_break_the_screen() {
    let mut calculator = calculator();
    type_in(&mut calculator, &"1+".repeat(100));
    let rows = rows(&calculator, 30, 6);
    assert_eq!(rows.len(), 6);
    assert!(rows.iter().all(|row| row.chars().count() <= 30));
}

fn scientific() -> Calculator {
    let mut calculator = calculator();
    calculator.toggle_view();
    calculator
}

#[test]
fn the_basic_view_has_neither_the_functions_nor_the_status() {
    let rows = rows(&calculator(), 90, 12);
    assert!(rows.iter().all(|row| !row.contains("sqrt")), "{rows:?}");
    assert!(
        rows.iter().all(|row| !row.contains("Scientific")),
        "{rows:?}"
    );
    assert!(
        rows.get(2).is_some_and(|row| row.contains("Tab")),
        "{rows:?}"
    );
}

#[test]
fn the_scientific_view_adds_the_bases_the_functions_and_the_status() {
    let mut calculator = scientific();
    type_in(&mut calculator, "255");
    let rows = rows(&calculator, 90, 12);
    assert_eq!(rows.first().map(String::as_str), Some("> 255"));
    assert_eq!(rows.get(1).map(String::as_str), Some("= 255"));
    assert_eq!(
        rows.get(2).map(String::as_str),
        Some("hex 0xFF   bin 0b11111111   oct 0o377")
    );
    assert!(
        rows.get(3).is_some_and(|row| row.contains("mod")),
        "{rows:?}"
    );
    assert!(
        rows.get(4)
            .is_some_and(|row| row.contains("sqrt") && row.contains("mem")),
        "{rows:?}"
    );
    assert_eq!(
        rows.get(5).map(String::as_str),
        Some("Scientific view  ·  Degrees")
    );
}

#[test]
fn a_result_that_is_not_whole_leaves_the_line_of_the_bases_empty() {
    let mut calculator = scientific();
    type_in(&mut calculator, "1/4");
    let rows = rows(&calculator, 90, 12);
    assert_eq!(rows.get(1).map(String::as_str), Some("= 0.25"));
    assert_eq!(rows.get(2).map(String::as_str), Some(""));
    assert!(
        rows.get(3).is_some_and(|row| row.contains("mod")),
        "{rows:?}"
    );
}

#[test]
fn the_status_follows_the_angle_and_the_memory() {
    let mut calculator = scientific();
    calculator.cycle_angle();
    type_in(&mut calculator, "12");
    calculator.memory_add();
    let rows = rows(&calculator, 90, 12);
    assert_eq!(
        rows.get(5).map(String::as_str),
        Some("Scientific view  ·  Radians  ·  M = 12")
    );
    calculator.cycle_angle();
    let rows = self::rows(&calculator, 90, 12);
    assert!(
        rows.get(5).is_some_and(|row| row.contains("Gradians")),
        "{rows:?}"
    );
}

#[test]
fn the_history_comes_after_the_longer_header_of_the_scientific_view() {
    let mut calculator = scientific();
    type_in(&mut calculator, "2*3");
    calculator.submit();
    let rows = rows(&calculator, 90, 12);
    assert_eq!(rows.get(7).map(String::as_str), Some("History"));
    assert_eq!(rows.get(8).map(String::as_str), Some("  2*3  = 6"));
}
