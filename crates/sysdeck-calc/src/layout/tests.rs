#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use super::*;
use crate::keypad::BASIC;

fn key_named(label: &str) -> usize {
    BASIC.iter().position(|key| key.label == label).unwrap()
}

fn placed(layout: &Layout, label: &str) -> Area {
    layout.keys.get(key_named(label)).unwrap().area
}

#[test]
fn below_the_least_size_there_are_no_keys_and_the_display_has_it_all() {
    for (width, height) in [
        (MIN_WIDTH - 1, 40),
        (200, MIN_HEIGHT - 1),
        (0, 0),
        (MIN_WIDTH - 1, MIN_HEIGHT - 1),
    ] {
        let layout = layout(width, height, View::Basic);
        assert_eq!(layout.tier, Tier::Text, "{width}x{height}");
        assert!(layout.keys.is_empty());
        assert_eq!(
            layout.display,
            Area {
                x: 0,
                y: 0,
                width,
                height
            }
        );
    }
}

#[test]
fn the_least_sizes_are_those_of_the_keys_and_the_lines() {
    assert_eq!((MIN_WIDTH, MIN_HEIGHT, ROOMY_HEIGHT), (30, 9, 13));
    assert_eq!(
        layout(MIN_WIDTH, MIN_HEIGHT, View::Basic).tier,
        Tier::Compact
    );
    assert_eq!(
        layout(MIN_WIDTH, ROOMY_HEIGHT - 1, View::Basic).tier,
        Tier::Compact
    );
    assert_eq!(
        layout(MIN_WIDTH, ROOMY_HEIGHT, View::Basic).tier,
        Tier::Roomy
    );
    assert_eq!(layout(MIN_WIDTH, 200, View::Basic).tier, Tier::Roomy);
}

#[test]
fn the_rows_are_one_under_the_other_when_compact_and_a_line_apart_when_roomy() {
    let compact = layout(MIN_WIDTH, MIN_HEIGHT, View::Basic);
    let roomy = layout(MIN_WIDTH, ROOMY_HEIGHT, View::Basic);
    assert_eq!(placed(&compact, "7").y, DISPLAY_LINES + 1);
    assert_eq!(placed(&compact, "C").y, DISPLAY_LINES);
    assert_eq!(placed(&compact, "=").y, DISPLAY_LINES + 4);
    assert_eq!(placed(&roomy, "7").y, DISPLAY_LINES + 2);
    assert_eq!(placed(&roomy, "=").y, DISPLAY_LINES + 8);
}

#[test]
fn a_key_is_as_wide_as_the_area_allows_within_its_limits_and_the_keypad_is_centered() {
    let narrow = layout(MIN_WIDTH, MIN_HEIGHT, View::Basic);
    assert_eq!(placed(&narrow, "C").width, MIN_KEY_WIDTH);
    assert_eq!(placed(&narrow, "C").x, 0);
    let middle = layout(40, MIN_HEIGHT, View::Basic);
    assert_eq!(placed(&middle, "C").width, 8);
    assert_eq!(placed(&middle, "C").x, 0);
    let wide = layout(100, MIN_HEIGHT, View::Basic);
    assert_eq!(placed(&wide, "C").width, MAX_KEY_WIDTH);
    assert_eq!(placed(&wide, "C").x, (100 - 5 * MAX_KEY_WIDTH) / 2);
    assert_eq!(placed(&wide, "=").width, 2 * MAX_KEY_WIDTH);
}

#[test]
fn the_display_is_above_the_keys_and_has_the_whole_width() {
    let layout = layout(60, 20, View::Basic);
    assert_eq!(
        layout.display,
        Area {
            x: 0,
            y: 0,
            width: 60,
            height: DISPLAY_LINES
        }
    );
    assert!(
        layout
            .keys
            .iter()
            .all(|placed| placed.area.y >= DISPLAY_LINES)
    );
}

#[test]
fn every_key_is_placed_once_inside_the_area_and_none_over_another() {
    for (width, height) in [(30, 9), (30, 13), (44, 12), (80, 24), (120, 40), (300, 100)] {
        let layout = layout(width, height, View::Basic);
        assert_eq!(layout.keys.len(), BASIC.len());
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
fn a_click_on_any_cell_of_a_key_is_that_key_and_on_the_next_cell_is_not() {
    let layout = layout(80, 24, View::Basic);
    for placed in &layout.keys {
        let area = placed.area;
        let (last_x, y) = (area.x + area.width - 1, area.y);
        assert_eq!(layout.key_at(area.x, y), Some(placed.key));
        assert_eq!(layout.key_at(last_x, y), Some(placed.key));
        assert_ne!(layout.key_at(area.x, y + 1), Some(placed.key));
        if area.x > 0 {
            assert_ne!(layout.key_at(area.x - 1, y), Some(placed.key));
        }
        assert_ne!(layout.key_at(last_x + 1, y), Some(placed.key));
    }
}

#[test]
fn the_wide_key_answers_in_both_of_its_columns() {
    let layout = layout(80, 24, View::Basic);
    let equals = key_named("=");
    let area = placed(&layout, "=");
    assert_eq!(layout.key_at(area.x, area.y), Some(equals));
    assert_eq!(layout.key_at(area.x + 9, area.y), Some(equals));
    assert_eq!(layout.key_at(area.x + 17, area.y), Some(equals));
}

#[test]
fn the_display_the_free_lines_and_the_outside_are_no_key() {
    let roomy = layout(80, 24, View::Basic);
    assert_eq!(roomy.key_at(40, 0), None);
    assert_eq!(roomy.key_at(40, DISPLAY_LINES - 1), None);
    let seven = placed(&roomy, "7");
    assert_eq!(roomy.key_at(seven.x, seven.y - 1), None);
    assert_eq!(roomy.key_at(seven.x, seven.y + 1), None);
    assert_eq!(roomy.key_at(0, 23), None);
    assert_eq!(roomy.key_at(80, DISPLAY_LINES), None);
    assert_eq!(roomy.key_at(u16::MAX, u16::MAX), None);
    let text = layout(20, 5, View::Basic);
    assert_eq!(text.key_at(5, 2), None);
}

#[test]
fn a_hit_is_a_key_or_the_whole_line_of_the_answer() {
    let layout = layout(80, 24, View::Basic);
    for placed in &layout.keys {
        let area = placed.area;
        assert_eq!(layout.hit(area.x, area.y), Some(Hit::Key(placed.key)));
    }
    for x in [0, 1, 40, 79] {
        assert_eq!(layout.hit(x, ANSWER_LINE), Some(Hit::Answer), "{x}");
    }
    for y in [0, 1] {
        assert_eq!(layout.hit(40, y), None, "{y}");
    }
    // The last line of the display is the one of the view, over the whole width.
    for x in [0, 1, 40, 79] {
        assert_eq!(layout.hit(x, VIEW_LINE), Some(Hit::View), "{x}");
    }
    assert_eq!(layout.hit(80, VIEW_LINE), None);
    assert_eq!(layout.hit(80, ANSWER_LINE), None);
    // The first row of keys is under the display, and the cells beside it are no key.
    assert_eq!(layout.hit(5, DISPLAY_LINES), None);
    assert_eq!(layout.hit(40, DISPLAY_LINES), Some(Hit::Key(2)));
}

#[test]
fn the_answer_is_the_third_line_of_the_display_and_the_text_has_no_hits() {
    assert_eq!((ANSWER_LINE, DISPLAY_LINES), (2, 4));
    let text = layout(20, 5, View::Basic);
    for (x, y) in [(0, 0), (5, 2), (19, 4)] {
        assert_eq!(text.hit(x, y), None);
    }
    let compact = layout(MIN_WIDTH, MIN_HEIGHT, View::Basic);
    assert_eq!(compact.hit(0, ANSWER_LINE), Some(Hit::Answer));
}

#[test]
fn what_is_too_large_or_too_small_does_not_panic() {
    for (width, height) in [(u16::MAX, u16::MAX), (u16::MAX, 0), (0, u16::MAX), (1, 1)] {
        let layout = layout(width, height, View::Basic);
        assert_eq!(layout.key_at(width, height), None);
        assert_eq!(layout.key_at(0, 0), None);
    }
    let huge = layout(u16::MAX, u16::MAX, View::Basic);
    assert_eq!(huge.tier, Tier::Roomy);
    assert_eq!(huge.keys.len(), BASIC.len());
}
