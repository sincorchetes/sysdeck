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
