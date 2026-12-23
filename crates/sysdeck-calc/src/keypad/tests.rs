#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

use super::*;
use crate::DecimalMark;
use crate::state::Calculator;

fn find(label: &str) -> &'static Button {
    BASIC.iter().find(|key| key.label == label).unwrap()
}

/// What the panel will do when a key is pressed: the text typed, the mark, or the action.
fn press(calculator: &mut Calculator, label: &str) {
    match find(label).press {
        Press::Text(text) => text.chars().for_each(|c| calculator.type_char(c)),
        Press::Decimal => calculator.type_char('.'),
        Press::Do(action) => calculator.act(action),
    }
}

fn pressed(labels: &[&str]) -> Calculator {
    let mut calculator = Calculator::new(DecimalMark::Dot);
    for label in labels {
        press(&mut calculator, label);
    }
    calculator
}

#[test]
fn every_cell_of_the_grid_has_one_key_and_no_key_leaves_it() {
    for row in 0..ROWS {
        for col in 0..COLUMNS {
            let under = BASIC
                .iter()
                .filter(|key| key.row == row && (key.col..key.col + key.span).contains(&col))
                .count();
            assert_eq!(under, 1, "cell {col},{row}");
        }
    }
    for key in &BASIC {
        assert!(
            key.span >= 1 && key.col + key.span <= COLUMNS,
            "{}",
            key.label
        );
        assert!(key.row < ROWS, "{}", key.label);
    }
}

#[test]
fn the_labels_are_all_there_and_none_is_twice() {
    for (index, key) in BASIC.iter().enumerate() {
        assert!(!key.label.is_empty());
        assert!(
            BASIC
                .iter()
                .skip(index + 1)
                .all(|other| other.label != key.label),
            "{}",
            key.label
        );
    }
}

#[test]
fn what_a_key_types_is_ascii_and_a_word_has_room_on_its_sides() {
    for key in &BASIC {
        if let Press::Text(text) = key.press {
            assert!(text.is_ascii() && !text.is_empty(), "{}", key.label);
        }
    }
    assert_eq!(find("mod").press, Press::Text(" mod "));
    assert_eq!(find("÷").press, Press::Text("/"));
    assert_eq!(find("×").press, Press::Text("*"));
    assert_eq!(find("−").press, Press::Text("-"));
}

#[test]
fn only_the_equals_key_is_wide_and_it_is_the_last() {
    let wide: Vec<_> = BASIC.iter().filter(|key| key.span > 1).collect();
    assert_eq!(wide.len(), 1);
    assert_eq!(wide.first().map(|key| key.label), Some("="));
    assert_eq!(BASIC.last().map(|key| key.label), Some("="));
    assert_eq!(find("=").kind, Kind::Equals);
}

#[test]
fn the_keys_calculate_what_they_say() {
    let sums: [(&[&str], &str); 8] = [
        (&["7", "+", "8", "="], "15"),
        (&["(", "1", "+", "2", ")", "×", "3", "="], "9"),
        (&["8", "÷", "2", "="], "4"),
        (&["9", "−", "4", "="], "5"),
        (&["2", "^", "3", "="], "8"),
        (&["5", "!", "="], "120"),
        (&["7", "mod", "3", "="], "1"),
        (&["1", ".", "5", "+", "1", ".", "5", "="], "3"),
    ];
    for (keys, result) in sums {
        assert_eq!(pressed(keys).on_show(), Some(result), "{keys:?}");
    }
}

#[test]
fn ans_and_the_operators_go_on_from_the_last_result() {
    let calculator = pressed(&["7", "+", "8", "=", "ans", "+", "1", "="]);
    assert_eq!(calculator.on_show(), Some("16"));
    let calculator = pressed(&["7", "+", "8", "=", "×", "2", "="]);
    assert_eq!(calculator.on_show(), Some("30"));
}

#[test]
fn clear_empties_the_line_and_the_eraser_takes_the_last_character() {
    assert_eq!(pressed(&["1", "2", "C"]).input(), "");
    assert_eq!(pressed(&["1", "2", "⌫"]).input(), "1");
    assert_eq!(pressed(&["⌫"]).input(), "");
}
