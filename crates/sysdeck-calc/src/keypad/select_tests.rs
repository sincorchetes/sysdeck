#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::select::{Way, step};
use super::*;

fn at(label: &str) -> usize {
    BASIC.iter().position(|key| key.label == label).unwrap()
}

fn label(index: usize) -> &'static str {
    BASIC.get(index).unwrap().label
}

/// Where a step from the key `from` lands, by its label.
fn lands(from: &str, way: Way) -> &'static str {
    label(step(at(from), way))
}

const WAYS: [Way; 4] = [Way::Up, Way::Down, Way::Left, Way::Right];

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
fn a_number_that_is_not_a_key_is_taken_for_the_first_one() {
    for way in WAYS {
        assert_eq!(step(BASIC.len(), way), 0);
        assert_eq!(step(usize::MAX, way), 0);
    }
}

#[test]
fn a_step_always_lands_on_a_key() {
    for from in 0..BASIC.len() {
        for way in WAYS {
            assert!(step(from, way) < BASIC.len());
        }
    }
}

#[test]
fn right_and_then_left_comes_back_wherever_the_selection_moved() {
    for from in 0..BASIC.len() {
        let there = step(from, Way::Right);
        if there != from {
            assert_eq!(step(there, Way::Left), from, "{}", label(from));
        }
    }
}

#[test]
fn every_key_can_be_reached_from_the_first_one() {
    let mut seen = vec![false; BASIC.len()];
    let mut pending = vec![0];
    while let Some(index) = pending.pop() {
        if seen.get(index).copied() != Some(false) {
            continue;
        }
        seen[index] = true;
        pending.extend(WAYS.map(|way| step(index, way)));
    }
    assert!(seen.iter().all(|reached| *reached));
}
