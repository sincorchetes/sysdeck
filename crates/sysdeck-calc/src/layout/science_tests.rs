#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use super::*;
use crate::keypad::{KEYS, key_of};

fn find(label: &str) -> usize {
    (0..KEYS)
        .find(|&index| key_of(index).unwrap().label == label)
        .unwrap()
}

fn placed(layout: &Layout, label: &str) -> Area {
    layout
        .keys
        .iter()
        .find(|placed| placed.key == find(label))
        .unwrap()
        .area
}

fn scientific(width: u16, height: u16) -> Layout {
    layout(width, height, View::Scientific)
}

#[test]
fn the_basic_view_never_has_the_scientific_block_whatever_the_size() {
    for (width, height) in [(30, 9), (60, 13), (100, 40), (300, 100)] {
        let basic = layout(width, height, View::Basic);
        assert_eq!(basic.arrangement, Arrangement::Basic, "{width}x{height}");
        assert_eq!(basic.keys.len(), 24);
    }
}

#[test]
fn the_blocks_go_side_by_side_from_sixty_columns_and_one_over_the_other_from_thirteen_lines() {
    assert_eq!(
        (MIN_WIDTH_WIDE, MIN_HEIGHT_STACKED, ROOMY_HEIGHT_STACKED),
        (60, 13, 21)
    );
    // Wide: the width decides, from the least height of a keypad.
    assert_eq!(
        scientific(MIN_WIDTH_WIDE, MIN_HEIGHT).arrangement,
        Arrangement::Wide
    );
    assert_eq!(
        scientific(MIN_WIDTH_WIDE - 1, MIN_HEIGHT).arrangement,
        Arrangement::Basic
    );
    assert_eq!(scientific(200, 40).arrangement, Arrangement::Wide);
    // Stacked: not wide enough, but tall enough.
    assert_eq!(
        scientific(MIN_WIDTH_WIDE - 1, MIN_HEIGHT_STACKED).arrangement,
        Arrangement::Stacked
    );
    assert_eq!(
        scientific(MIN_WIDTH, MIN_HEIGHT_STACKED).arrangement,
        Arrangement::Stacked
    );
    assert_eq!(
        scientific(MIN_WIDTH, MIN_HEIGHT_STACKED - 1).arrangement,
        Arrangement::Basic
    );
    // The block does not fit: the basic keys, as in the basic view, and the keypad is still there.
    let narrow = scientific(MIN_WIDTH, MIN_HEIGHT);
    assert_eq!(
        (narrow.arrangement, narrow.tier, narrow.keys.len()),
        (Arrangement::Basic, Tier::Compact, 24)
    );
}

#[test]
fn below_the_least_size_it_is_the_text_in_either_view() {
    for (width, height) in [(MIN_WIDTH - 1, 40), (200, MIN_HEIGHT - 1), (0, 0)] {
        let text = scientific(width, height);
        assert_eq!(
            (text.tier, text.arrangement),
            (Tier::Text, Arrangement::Basic)
        );
        assert!(text.keys.is_empty() && text.hit(1, 1).is_none());
    }
}

#[test]
fn the_tier_follows_the_rows_of_the_arrangement() {
    // Wide has five rows, as the basic keypad: a free line between them from 13 lines.
    assert_eq!(scientific(80, ROOMY_HEIGHT - 1).tier, Tier::Compact);
    assert_eq!(scientific(80, ROOMY_HEIGHT).tier, Tier::Roomy);
    // Stacked has nine: from 21.
    assert_eq!(
        scientific(MIN_WIDTH, ROOMY_HEIGHT_STACKED - 1).tier,
        Tier::Compact
    );
    assert_eq!(
        scientific(MIN_WIDTH, ROOMY_HEIGHT_STACKED).tier,
        Tier::Roomy
    );
}

#[test]
fn side_by_side_the_rows_are_aligned_and_the_blocks_are_next_to_each_other() {
    let wide = scientific(80, 24);
    assert_eq!(wide.keys.len(), 44);
    for (science, basic) in [("sin", "C"), ("atan", "7"), ("cbrt", "4"), ("DEG", "1")] {
        assert_eq!(
            placed(&wide, science).y,
            placed(&wide, basic).y,
            "{science}"
        );
    }
    // The last of the first block ends where the first of the second one begins.
    let (last, first) = (placed(&wide, "acos"), placed(&wide, "C"));
    assert_eq!(last.x + last.width, first.x);
    // With ten columns of the least width the two blocks are the whole width.
    let narrow = scientific(MIN_WIDTH_WIDE, 13);
    assert_eq!(placed(&narrow, "sin").x, 0);
    let equals = placed(&narrow, "=");
    assert_eq!(equals.x + equals.width, MIN_WIDTH_WIDE);
    assert_eq!(placed(&narrow, "sin").width, MIN_KEY_WIDTH);
}

#[test]
fn one_over_the_other_the_scientific_rows_come_first_and_then_the_basic_ones() {
    let stacked = scientific(MIN_WIDTH, MIN_HEIGHT_STACKED);
    assert_eq!(stacked.tier, Tier::Compact);
    assert_eq!(placed(&stacked, "sin").y, DISPLAY_LINES);
    assert_eq!(placed(&stacked, "Sci").y, DISPLAY_LINES + 3);
    assert_eq!(placed(&stacked, "C").y, DISPLAY_LINES + 4);
    assert_eq!(placed(&stacked, "=").y, DISPLAY_LINES + 8);
    assert_eq!(placed(&stacked, "sin").x, placed(&stacked, "C").x);
    let roomy = scientific(MIN_WIDTH, ROOMY_HEIGHT_STACKED);
    assert_eq!(placed(&roomy, "C").y, DISPLAY_LINES + 8);
    assert_eq!(placed(&roomy, "=").y, DISPLAY_LINES + 16);
}

#[test]
fn every_key_of_each_arrangement_is_placed_once_inside_the_area_and_none_over_another() {
    for (width, height) in [
        (60, 9),
        (60, 13),
        (80, 24),
        (120, 40),
        (45, 13),
        (30, 21),
        (40, 30),
        (300, 100),
    ] {
        let layout = scientific(width, height);
        assert_eq!(layout.keys.len(), layout.arrangement.keys());
        for (index, placed) in layout.keys.iter().enumerate() {
            assert_eq!(placed.key, index);
            let area = placed.area;
            assert!(area.x + area.width <= width, "{width}x{height} {index}");
            assert!(area.y + area.height <= height, "{width}x{height} {index}");
            for other in layout.keys.iter().skip(index + 1) {
                let apart = area.x + area.width <= other.area.x
                    || other.area.x + other.area.width <= area.x
                    || area.y != other.area.y;
                assert!(apart, "{width}x{height} {index} {}", other.key);
            }
        }
    }
}

#[test]
fn a_click_on_any_key_of_the_scientific_block_is_that_key() {
    for (width, height) in [(80, 24), (40, 30)] {
        let layout = scientific(width, height);
        assert_eq!(layout.keys.len(), 44);
        for placed in &layout.keys {
            let area = placed.area;
            for x in [area.x, area.x + area.width - 1] {
                assert_eq!(
                    layout.hit(x, area.y),
                    Some(Hit::Key(placed.key)),
                    "{width}x{height}"
                );
            }
            assert_ne!(
                layout.hit(area.x + area.width, area.y),
                Some(Hit::Key(placed.key))
            );
        }
    }
}

#[test]
fn the_view_line_is_a_click_in_either_view_and_never_a_key() {
    for view in [View::Basic, View::Scientific] {
        let layout = layout(80, 24, view);
        for x in [0, 40, 79] {
            assert_eq!(layout.hit(x, VIEW_LINE), Some(Hit::View), "{view:?} {x}");
            assert_eq!(
                layout.hit(x, ANSWER_LINE),
                Some(Hit::Answer),
                "{view:?} {x}"
            );
        }
        assert_eq!(layout.hit(0, VIEW_LINE - 2), None);
        assert_eq!(layout.hit(80, VIEW_LINE), None);
    }
}

#[test]
fn any_size_in_the_scientific_view_does_not_panic() {
    for (width, height) in [
        (u16::MAX, u16::MAX),
        (u16::MAX, 0),
        (0, u16::MAX),
        (1, 1),
        (60, u16::MAX),
    ] {
        let layout = scientific(width, height);
        assert_eq!(layout.hit(width, height), None);
    }
    let huge = scientific(u16::MAX, u16::MAX);
    assert_eq!(
        (huge.arrangement, huge.tier, huge.keys.len()),
        (Arrangement::Wide, Tier::Roomy, 44)
    );
}
