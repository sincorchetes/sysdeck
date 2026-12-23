#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

use super::*;
use crate::state::{Calculator, View};
use crate::{Angle, DecimalMark};

fn find(label: &str) -> usize {
    (0..KEYS)
        .find(|&index| key_of(index).unwrap().label == label)
        .unwrap()
}

fn pressed(labels: &[&str]) -> Calculator {
    let mut calculator = Calculator::new(DecimalMark::Dot);
    for label in labels {
        calculator.press(key_of(find(label)).unwrap().press);
    }
    calculator
}

#[test]
fn every_cell_of_the_scientific_block_has_one_key_and_none_leaves_it() {
    for row in 0..SCIENCE_ROWS {
        for col in 0..COLUMNS {
            let under = SCIENCE
                .iter()
                .filter(|key| key.row == row && key.col == col)
                .count();
            assert_eq!(under, 1, "cell {col},{row}");
        }
    }
    for key in &SCIENCE {
        assert_eq!(key.span, 1, "{}", key.label);
        assert!(key.col < COLUMNS && key.row < SCIENCE_ROWS, "{}", key.label);
    }
}

#[test]
fn the_labels_of_both_blocks_are_all_there_and_none_is_twice() {
    for index in 0..KEYS {
        let key = key_of(index).unwrap();
        assert!(!key.label.is_empty());
        for other in (index + 1)..KEYS {
            assert_ne!(key.label, key_of(other).unwrap().label, "{}", key.label);
        }
    }
    assert_eq!(KEYS, 44);
    assert!(key_of(KEYS).is_none() && key_of(usize::MAX).is_none());
}

#[test]
fn what_a_function_types_is_ascii_and_opens_its_parenthesis() {
    for key in &SCIENCE {
        match (key.kind, key.press) {
            (Kind::Function, Press::Text(text)) => {
                assert!(text.is_ascii() && !text.is_empty(), "{}", key.label);
                let is_call = text.ends_with('(');
                let is_name = matches!(text, "pi" | "e" | "mem");
                assert!(is_call || is_name, "{}", key.label);
            }
            (Kind::Mode, Press::Do(_)) => {}
            other => panic!("{}: {other:?}", key.label),
        }
    }
}

#[test]
fn the_functions_calculate_what_they_say() {
    let sums: [(&[&str], &str); 8] = [
        (&["sqrt", "9", ")", "="], "3"),
        (&["cbrt", "2", "7", ")", "="], "3"),
        (&["abs", "−", "4", ")", "="], "4"),
        (&["sin", "9", "0", ")", "="], "1"),
        (&["ln", "e", ")", "="], "1"),
        (&["log", "1", "0", "0", ")", "="], "2"),
        (&["exp", "0", ")", "="], "1"),
        (&["π", "×", "2", "="], "6.28318530718"),
    ];
    for (keys, result) in sums {
        assert_eq!(pressed(keys).on_show(), Some(result), "{keys:?}");
    }
}

#[test]
fn the_inverse_functions_and_the_tangent_answer_in_degrees() {
    for (keys, result) in [
        (&["asin", "1", ")", "="][..], "90"),
        (&["acos", "0", ")", "="][..], "90"),
        (&["atan", "1", ")", "="][..], "45"),
        (&["tan", "4", "5", ")", "="][..], "1"),
        (&["cos", "6", "0", ")", "="][..], "0.5"),
    ] {
        assert_eq!(pressed(keys).on_show(), Some(result), "{keys:?}");
    }
}

#[test]
fn the_angle_key_changes_the_unit_the_same_as_its_shortcut() {
    let mut calculator = pressed(&["DEG"]);
    assert_eq!(calculator.angle(), Angle::Radians);
    calculator.press(key_of(find("DEG")).unwrap().press);
    assert_eq!(calculator.angle(), Angle::Gradians);
    calculator.press(key_of(find("DEG")).unwrap().press);
    assert_eq!(calculator.angle(), Angle::Degrees);
}

#[test]
fn the_memory_keys_add_subtract_and_forget_and_mem_reads_it() {
    let calculator = pressed(&["8", "M+"]);
    assert_eq!(calculator.memory_shown().as_deref(), Some("8"));
    let calculator = pressed(&["8", "M+", "C", "3", "M−"]);
    assert_eq!(calculator.memory_shown().as_deref(), Some("5"));
    let calculator = pressed(&["8", "M+", "MC"]);
    assert_eq!(calculator.memory_shown(), None);
    let calculator = pressed(&["8", "M+", "C", "mem", "+", "1", "="]);
    assert_eq!(calculator.on_show(), Some("9"));
}

#[test]
fn the_view_key_changes_the_view_as_f2_does() {
    let calculator = pressed(&["Sci"]);
    assert_eq!(calculator.view(), View::Scientific);
    let calculator = pressed(&["Sci", "Sci"]);
    assert_eq!(calculator.view(), View::Basic);
}

#[test]
fn the_cell_of_a_key_depends_on_the_arrangement() {
    let cell = |arrangement: Arrangement, label: &str| arrangement.cell(find(label));
    let at = |col, row, span| Some(Cell { col, row, span });
    // The basic block alone has no scientific key; the blocks side by side move the basic one right.
    assert_eq!(cell(Arrangement::Basic, "7"), at(0, 1, 1));
    assert_eq!(cell(Arrangement::Basic, "sin"), None);
    assert_eq!(cell(Arrangement::Wide, "7"), at(5, 1, 1));
    assert_eq!(cell(Arrangement::Wide, "="), at(8, 4, 2));
    assert_eq!(cell(Arrangement::Wide, "sin"), at(0, 0, 1));
    assert_eq!(cell(Arrangement::Wide, "Sci"), at(4, 3, 1));
    // One over the other, they move it down.
    assert_eq!(cell(Arrangement::Stacked, "7"), at(0, 5, 1));
    assert_eq!(cell(Arrangement::Stacked, "="), at(3, 8, 2));
    assert_eq!(cell(Arrangement::Stacked, "sin"), at(0, 0, 1));
    assert_eq!(cell(Arrangement::Stacked, "Sci"), at(4, 3, 1));
    // Nothing is a cell past the keys.
    for arrangement in [Arrangement::Basic, Arrangement::Wide, Arrangement::Stacked] {
        assert_eq!(arrangement.cell(KEYS), None);
        assert_eq!(arrangement.cell(usize::MAX), None);
    }
}

#[test]
fn an_arrangement_says_its_grid_and_how_many_keys_it_has() {
    let grid = |arrangement: Arrangement| {
        (
            arrangement.columns(),
            arrangement.rows(),
            arrangement.keys(),
        )
    };
    assert_eq!(grid(Arrangement::Basic), (5, 5, 24));
    assert_eq!(grid(Arrangement::Wide), (10, 5, 44));
    assert_eq!(grid(Arrangement::Stacked), (5, 9, 44));
    // Every key of an arrangement is a cell of its grid, and no two share one.
    for arrangement in [Arrangement::Basic, Arrangement::Wide, Arrangement::Stacked] {
        let mut taken = std::collections::HashSet::new();
        for index in 0..arrangement.keys() {
            let cell = arrangement.cell(index).unwrap();
            assert!(
                cell.col + cell.span <= arrangement.columns(),
                "{arrangement:?} {index}"
            );
            assert!(cell.row < arrangement.rows(), "{arrangement:?} {index}");
            for col in cell.col..cell.col + cell.span {
                assert!(taken.insert((col, cell.row)), "{arrangement:?} {index}");
            }
        }
    }
}
