#![allow(clippy::unwrap_used)]

use crossterm::event::{KeyEventKind, KeyEventState, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::keypad::{KEYS, key_of};
use crate::ui::Zone;

fn key(panel: &mut CalcPanel, code: KeyCode) {
    let event = KeyEvent {
        code,
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    };
    assert!(panel.handle_key_event(event, Focus::Work).is_empty());
}

fn type_in(panel: &mut CalcPanel, text: &str) {
    text.chars().for_each(|c| key(panel, KeyCode::Char(c)));
}

/// A panel that was drawn in an area with room for the keys, as it is when it is in front.
fn with_keys() -> CalcPanel {
    let mut panel = CalcPanel::new(DecimalMark::Dot);
    draw_in(&mut panel, 60, 20);
    panel
}

fn draw_in(panel: &mut CalcPanel, width: u16, height: u16) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| panel.draw(frame, frame.area()))
        .unwrap();
}

fn at(label: &str) -> usize {
    (0..KEYS)
        .find(|&index| key_of(index).unwrap().label == label)
        .unwrap()
}

#[test]
fn tab_does_nothing_until_the_keys_have_been_drawn_and_then_it_takes_the_arrows() {
    let mut panel = CalcPanel::new(DecimalMark::Dot);
    key(&mut panel, KeyCode::Tab);
    assert_eq!(panel.ui.zone(), Zone::Line);
    draw_in(&mut panel, 60, 20);
    key(&mut panel, KeyCode::Tab);
    assert_eq!(panel.ui.zone(), Zone::Keypad);
    key(&mut panel, KeyCode::Tab);
    assert_eq!(panel.ui.zone(), Zone::Line);
}

#[test]
fn the_arrows_move_the_selection_and_enter_presses_the_selected_key() {
    let mut panel = with_keys();
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::Down);
    assert_eq!(panel.ui.selected(), at("7"));
    key(&mut panel, KeyCode::Enter);
    assert_eq!(panel.calculator.input(), "7");
    key(&mut panel, KeyCode::Right);
    key(&mut panel, KeyCode::Char(' '));
    assert_eq!(panel.calculator.input(), "78");
    assert_eq!(panel.ui.pressed(), Some(at("8")));
}

#[test]
fn enter_over_the_keys_presses_and_does_not_calculate_the_line() {
    let mut panel = with_keys();
    type_in(&mut panel, "2+3");
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::Enter);
    // The selected key is the first one, `C`: it cleared the line, it did not calculate it.
    assert_eq!(panel.calculator.input(), "");
    assert!(panel.calculator.history().is_empty());
}

fn key_with(panel: &mut CalcPanel, code: KeyCode, modifiers: KeyModifiers) {
    let event = KeyEvent {
        code,
        modifiers,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    };
    panel.handle_key_event(event, Focus::Work);
}

#[test]
fn each_arrow_moves_the_selection_its_own_way() {
    let mut panel = with_keys();
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::Down);
    key(&mut panel, KeyCode::Right);
    assert_eq!(panel.ui.selected(), at("8"));
    key(&mut panel, KeyCode::Left);
    assert_eq!(panel.ui.selected(), at("7"));
    key(&mut panel, KeyCode::Right);
    key(&mut panel, KeyCode::Down);
    assert_eq!(panel.ui.selected(), at("5"));
    key(&mut panel, KeyCode::Up);
    assert_eq!(panel.ui.selected(), at("8"));
}

#[test]
fn a_key_with_a_modifier_is_not_for_the_keys() {
    for modifiers in [
        KeyModifiers::SHIFT,
        KeyModifiers::CONTROL,
        KeyModifiers::ALT,
    ] {
        for code in [
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::Left,
            KeyCode::Right,
            KeyCode::Enter,
            KeyCode::Char(' '),
            KeyCode::Esc,
        ] {
            let mut panel = with_keys();
            key(&mut panel, KeyCode::Tab);
            // The `8` is not on an edge: every arrow would move from it.
            key(&mut panel, KeyCode::Down);
            key(&mut panel, KeyCode::Right);
            key_with(&mut panel, code, modifiers);
            let what = format!("{code:?} {modifiers:?}");
            assert_eq!(panel.ui.selected(), at("8"), "{what}");
            assert_eq!(panel.ui.zone(), Zone::Keypad, "{what}");
            assert!(!panel.calculator.input().contains('8'), "{what}");
        }
    }
}

#[test]
fn the_equals_key_calculates() {
    let mut panel = with_keys();
    type_in(&mut panel, "2+3");
    key(&mut panel, KeyCode::Tab);
    for _ in 0..4 {
        key(&mut panel, KeyCode::Down);
    }
    key(&mut panel, KeyCode::Right);
    key(&mut panel, KeyCode::Right);
    key(&mut panel, KeyCode::Right);
    assert_eq!(panel.ui.selected(), at("="));
    key(&mut panel, KeyCode::Enter);
    assert_eq!(panel.calculator.on_show(), Some("5"));
}

#[test]
fn the_up_and_down_arrows_walk_the_history_on_the_line_and_the_keys_over_them() {
    let mut panel = with_keys();
    type_in(&mut panel, "1+1");
    key(&mut panel, KeyCode::Enter);
    key(&mut panel, KeyCode::Up);
    assert_eq!(panel.calculator.input(), "1+1");
    key(&mut panel, KeyCode::Esc);
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::Down);
    assert_eq!(panel.calculator.input(), "");
    assert_eq!(panel.ui.selected(), at("7"));
}

#[test]
fn escape_over_the_keys_gives_back_the_line_without_clearing_it() {
    let mut panel = with_keys();
    type_in(&mut panel, "5");
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::Esc);
    assert_eq!(panel.ui.zone(), Zone::Line);
    assert_eq!(panel.calculator.input(), "5");
    assert!(!panel.take_focus_release());
    key(&mut panel, KeyCode::Esc);
    assert_eq!(panel.calculator.input(), "");
}

#[test]
fn the_line_can_be_typed_at_any_time_and_lights_the_key_that_says_it() {
    let mut panel = with_keys();
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::Char('9'));
    assert_eq!(panel.calculator.input(), "9");
    assert_eq!(panel.ui.pressed(), Some(at("9")));
    key(&mut panel, KeyCode::Backspace);
    assert_eq!(panel.calculator.input(), "");
    assert_eq!(panel.ui.pressed(), Some(at("⌫")));
    type_in(&mut panel, "4");
    key(&mut panel, KeyCode::Char('='));
    assert_eq!(panel.calculator.on_show(), Some("4"));
    assert_eq!(panel.ui.pressed(), Some(at("=")));
    assert_eq!(panel.ui.zone(), Zone::Keypad);
}

#[test]
fn the_lit_key_goes_out_with_the_next_key() {
    let mut panel = with_keys();
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::Enter);
    assert_eq!(panel.ui.pressed(), Some(at("C")));
    key(&mut panel, KeyCode::Right);
    assert_eq!(panel.ui.pressed(), None);
}

#[test]
fn a_space_on_the_line_is_typed_and_a_key_with_a_modifier_is_not_for_the_keys() {
    let mut panel = with_keys();
    type_in(&mut panel, "1 ");
    assert_eq!(panel.calculator.input(), "1 ");
    key(&mut panel, KeyCode::Tab);
    let event = KeyEvent {
        code: KeyCode::Right,
        modifiers: KeyModifiers::CONTROL,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    };
    panel.handle_key_event(event, Focus::Work);
    assert_eq!(panel.ui.selected(), 0);
}

#[test]
fn the_keys_of_a_panel_that_has_no_focus_do_nothing() {
    let mut panel = with_keys();
    let event = KeyEvent {
        code: KeyCode::Tab,
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    };
    panel.handle_key_event(event, Focus::Sidebar);
    assert_eq!(panel.ui.zone(), Zone::Line);
}

#[test]
fn when_the_area_shrinks_the_line_has_the_arrows_again() {
    let mut panel = with_keys();
    key(&mut panel, KeyCode::Tab);
    assert_eq!(panel.ui.zone(), Zone::Keypad);
    draw_in(&mut panel, 20, 6);
    assert_eq!(panel.ui.zone(), Zone::Line);
    key(&mut panel, KeyCode::Tab);
    assert_eq!(panel.ui.zone(), Zone::Line);
}
