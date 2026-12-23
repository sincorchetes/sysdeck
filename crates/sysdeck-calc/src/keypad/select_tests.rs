#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::select::{Way, step};
use super::*;

const BASIC_ONLY: Arrangement = Arrangement::Basic;

fn at(label: &str) -> usize {
    (0..KEYS)
        .find(|&index| key_of(index).unwrap().label == label)
        .unwrap()
}

fn label(index: usize) -> &'static str {
    key_of(index).unwrap().label
}

/// Where a step from the key `from` lands, by its label, in an arrangement.
fn lands_in(arrangement: Arrangement, from: &str, way: Way) -> &'static str {
    label(step(at(from), way, arrangement))
}

fn lands(from: &str, way: Way) -> &'static str {
    lands_in(BASIC_ONLY, from, way)
}

const WAYS: [Way; 4] = [Way::Up, Way::Down, Way::Left, Way::Right];
const ARRANGEMENTS: [Arrangement; 3] =
    [Arrangement::Basic, Arrangement::Wide, Arrangement::Stacked];

#[test]
fn the_arrows_go_to_the_neighbour_in_the_middle_of_the_grid() {
    assert_eq!(lands("5", Way::Up), "8");
    assert_eq!(lands("5", Way::Down), "2");
    assert_eq!(lands("5", Way::Left), "4");
    assert_eq!(lands("5", Way::Right), "6");
}

#[test]
fn at_an_edge_the_selection_stays_and_does_not_wrap() {
    assert_eq!(lands("C", Way::Up), "C");
    assert_eq!(lands("C", Way::Left), "C");
    assert_eq!(lands("7", Way::Left), "7");
    assert_eq!(lands("÷", Way::Right), "÷");
    assert_eq!(lands("÷", Way::Up), "÷");
    assert_eq!(lands("0", Way::Down), "0");
    assert_eq!(lands("0", Way::Left), "0");
    assert_eq!(lands("=", Way::Right), "=");
    assert_eq!(lands("=", Way::Down), "=");
}

#[test]
fn the_wide_key_is_reached_from_both_of_the_columns_it_covers() {
    assert_eq!(lands("ans", Way::Down), "=");
    assert_eq!(lands("+", Way::Down), "=");
    assert_eq!(lands("⌫", Way::Right), "=");
    assert_eq!(lands("=", Way::Left), "⌫");
    // It goes up by the first of its columns.
    assert_eq!(lands("=", Way::Up), "ans");
}

#[test]
fn a_number_that_is_not_a_key_of_the_arrangement_is_taken_for_the_first_one() {
    for way in WAYS {
        assert_eq!(step(KEYS, way, Arrangement::Stacked), 0);
        assert_eq!(step(usize::MAX, way, Arrangement::Wide), 0);
        // A key of the scientific block is not one of the basic arrangement.
        assert_eq!(step(at("sin"), way, Arrangement::Basic), 0);
        assert_eq!(step(BASIC.len(), way, Arrangement::Basic), 0);
    }
}

#[test]
fn a_step_always_lands_on_a_key_of_the_arrangement() {
    for arrangement in ARRANGEMENTS {
        for from in 0..arrangement.keys() {
            for way in WAYS {
                assert!(step(from, way, arrangement) < arrangement.keys());
            }
        }
    }
}

#[test]
fn right_and_then_left_comes_back_wherever_the_selection_moved() {
    for arrangement in ARRANGEMENTS {
        for from in 0..arrangement.keys() {
            let there = step(from, Way::Right, arrangement);
            if there != from {
                assert_eq!(
                    step(there, Way::Left, arrangement),
                    from,
                    "{:?} {}",
                    arrangement,
                    label(from)
                );
            }
        }
    }
}

#[test]
fn every_key_of_each_arrangement_can_be_reached_from_the_first_one() {
    for arrangement in ARRANGEMENTS {
        let mut seen = vec![false; arrangement.keys()];
        let mut pending = vec![0];
        while let Some(index) = pending.pop() {
            if seen.get(index).copied() != Some(false) {
                continue;
            }
            seen[index] = true;
            pending.extend(WAYS.map(|way| step(index, way, arrangement)));
        }
        assert!(seen.iter().all(|reached| *reached), "{arrangement:?}");
    }
}

#[test]
fn side_by_side_the_selection_crosses_from_the_basic_block_to_the_scientific_one_and_back() {
    let wide = Arrangement::Wide;
    assert_eq!(lands_in(wide, "C", Way::Left), "acos");
    assert_eq!(lands_in(wide, "7", Way::Left), "sqrt");
    assert_eq!(lands_in(wide, "4", Way::Left), "mem");
    assert_eq!(lands_in(wide, "1", Way::Left), "Sci");
    assert_eq!(lands_in(wide, "acos", Way::Right), "C");
    assert_eq!(lands_in(wide, "Sci", Way::Right), "1");
    // The scientific block has four rows: below the `1` row there is `0`, and the cell left of it is
    // empty, so the selection stays.
    assert_eq!(lands_in(wide, "0", Way::Left), "0");
    // The edges of the whole grid are still edges.
    assert_eq!(lands_in(wide, "sin", Way::Left), "sin");
    assert_eq!(lands_in(wide, "÷", Way::Right), "÷");
    // Inside a block it moves as it does alone.
    assert_eq!(lands_in(wide, "ln", Way::Up), "cos");
    assert_eq!(lands_in(wide, "ln", Way::Down), "abs");
}

#[test]
fn stacked_the_selection_crosses_from_the_last_scientific_row_to_the_first_basic_one_and_back() {
    let stacked = Arrangement::Stacked;
    assert_eq!(lands_in(stacked, "DEG", Way::Down), "C");
    assert_eq!(lands_in(stacked, "Sci", Way::Down), "÷");
    assert_eq!(lands_in(stacked, "C", Way::Up), "DEG");
    assert_eq!(lands_in(stacked, "÷", Way::Up), "Sci");
    assert_eq!(lands_in(stacked, "sin", Way::Up), "sin");
    assert_eq!(lands_in(stacked, "=", Way::Down), "=");
    // The wide key still goes up by its first column.
    assert_eq!(lands_in(stacked, "=", Way::Up), "ans");
}
