#![allow(clippy::unwrap_used)]

use crossterm::event::{KeyEventKind, KeyEventState, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::keypad::{KEYS, key_of};
use crate::layout::layout;
use crate::state::View;
use crate::ui::Zone;

/// Where the panel is drawn on the screen of these tests: not at the corner, so that a click is
/// told by the screen's places and not by the panel's.
const AT: Rect = Rect::new(3, 2, 60, 20);

fn drawn_at(area: Rect) -> CalcPanel {
    let mut panel = CalcPanel::new(DecimalMark::Dot);
    let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
    terminal.draw(|frame| panel.draw(frame, area)).unwrap();
    panel
}

fn event(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

fn click(panel: &mut CalcPanel, column: u16, row: u16) {
    let left = MouseEventKind::Down(MouseButton::Left);
    assert!(panel.handle_mouse(event(left, column, row)).is_empty());
}

fn at(label: &str) -> usize {
    (0..KEYS)
        .find(|&index| key_of(index).unwrap().label == label)
        .unwrap()
}

/// The place on the screen of the first cell of a key, and of its last, when the panel is at `AT`.
fn cells(label: &str) -> ((u16, u16), (u16, u16)) {
    let area = layout(AT.width, AT.height, View::Basic).keys[at(label)].area;
    let first = (AT.x + area.x, AT.y + area.y);
    (first, (first.0 + area.width - 1, first.1))
}

fn click_key(panel: &mut CalcPanel, label: &str) {
    let ((column, row), _) = cells(label);
    click(panel, column, row);
}

#[test]
fn the_panel_wants_the_mouse() {
    assert!(CalcPanel::new(DecimalMark::Dot).wants_mouse());
}

#[test]
fn a_click_on_a_key_presses_it_selects_it_and_lights_it() {
    let mut panel = drawn_at(AT);
    click_key(&mut panel, "7");
    assert_eq!(panel.calculator.input(), "7");
    assert_eq!(panel.ui.selected(), at("7"));
    assert_eq!(panel.ui.pressed(), Some(at("7")));
    assert_eq!(panel.ui.zone(), Zone::Line);
}

#[test]
fn the_clicks_calculate_like_the_keys() {
    let mut panel = drawn_at(AT);
    for label in ["2", "+", "3", "="] {
        click_key(&mut panel, label);
    }
    assert_eq!(panel.calculator.on_show(), Some("5"));
}

#[test]
fn every_cell_of_a_key_is_the_key_and_the_wide_one_answers_in_both_columns() {
    for label in ["7", "="] {
        let (first, last) = cells(label);
        let mut panel = drawn_at(AT);
        click(&mut panel, first.0, first.1);
        click(&mut panel, last.0, last.1);
        assert_eq!(panel.ui.selected(), at(label), "{label}");
    }
    let mut panel = drawn_at(AT);
    let (first, last) = cells("=");
    click(&mut panel, last.0, last.1);
    assert_eq!(panel.ui.pressed(), Some(at("=")));
    assert!(last.0 > first.0 + 9);
}

#[test]
fn a_click_that_is_not_on_a_key_or_the_answer_does_nothing() {
    let (first, _) = cells("7");
    for (column, row) in [
        (first.0 - 1, first.1),
        (first.0, first.1 - 1),
        (first.0, first.1 + 1),
        (AT.x, AT.y),
        (AT.x + 5, AT.y + 1),
        (AT.x + 5, AT.y + 3),
        (0, 0),
        (79, 29),
        (AT.x + AT.width, AT.y + 5),
        (AT.x + 5, AT.y + AT.height),
    ] {
        let mut panel = drawn_at(AT);
        click(&mut panel, column, row);
        assert_eq!(panel.calculator.input(), "", "{column},{row}");
        assert_eq!(panel.ui.pressed(), None, "{column},{row}");
        assert_eq!(panel.ui.selected(), 0, "{column},{row}");
    }
}

#[test]
fn a_click_on_the_answer_copies_it() {
    for column in [AT.x, AT.x + 30, AT.x + AT.width - 1] {
        let mut copy = drawn_at(AT);
        for label in ["2", "+", "3"] {
            click_key(&mut copy, label);
        }
        click(&mut copy, column, AT.y + 2);
        assert_eq!(copy.take_clipboard().as_deref(), Some("5"), "{column}");
        assert_eq!(copy.calculator.copied(), Some("5"));
    }
    // The line is not the answer: a click there copies nothing.
    let mut other = drawn_at(AT);
    click_key(&mut other, "4");
    click(&mut other, AT.x + 4, AT.y + 1);
    assert_eq!(other.take_clipboard(), None);
}

#[test]
fn only_the_left_button_pressed_does_something() {
    let (first, _) = cells("7");
    let mut panel = drawn_at(AT);
    for kind in [
        MouseEventKind::Down(MouseButton::Right),
        MouseEventKind::Down(MouseButton::Middle),
        MouseEventKind::Up(MouseButton::Left),
        MouseEventKind::Drag(MouseButton::Left),
        MouseEventKind::Moved,
        MouseEventKind::ScrollLeft,
        MouseEventKind::ScrollRight,
    ] {
        panel.handle_mouse(event(kind, first.0, first.1));
    }
    assert_eq!(panel.calculator.input(), "");
}

#[test]
fn the_wheel_walks_the_history_as_the_arrows_do() {
    let mut panel = drawn_at(AT);
    for label in ["1", "+", "1", "="] {
        click_key(&mut panel, label);
    }
    panel.handle_mouse(event(MouseEventKind::ScrollUp, AT.x + 5, AT.y + 5));
    assert_eq!(panel.calculator.input(), "1+1");
    panel.handle_mouse(event(MouseEventKind::ScrollDown, AT.x + 5, AT.y + 5));
    assert_eq!(panel.calculator.input(), "");
}

#[test]
fn the_lit_key_goes_out_with_the_next_event_of_the_mouse() {
    let mut panel = drawn_at(AT);
    click_key(&mut panel, "7");
    assert_eq!(panel.ui.pressed(), Some(at("7")));
    panel.handle_mouse(event(MouseEventKind::Moved, 0, 0));
    assert_eq!(panel.ui.pressed(), None);
}

#[test]
fn a_click_over_the_keys_leaves_the_zone_as_it_was() {
    let mut panel = drawn_at(AT);
    let tab = KeyEvent {
        code: KeyCode::Tab,
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    };
    panel.handle_key_event(tab, Focus::Work);
    assert_eq!(panel.ui.zone(), Zone::Keypad);
    click_key(&mut panel, "9");
    assert_eq!(panel.ui.zone(), Zone::Keypad);
    assert_eq!(panel.ui.selected(), at("9"));
    assert_eq!(panel.calculator.input(), "9");
}

#[test]
fn before_a_drawing_and_without_room_for_keys_a_click_does_nothing() {
    let mut panel = CalcPanel::new(DecimalMark::Dot);
    click(&mut panel, 5, 5);
    assert_eq!(panel.calculator.input(), "");
    let mut small = drawn_at(Rect::new(3, 2, 40, 8));
    for (column, row) in [(10, 3), (10, 5), (3, 2), (42, 9)] {
        click(&mut small, column, row);
    }
    assert_eq!(small.calculator.input(), "");
    assert!(small.take_clipboard().is_none());
}

#[test]
fn the_clicks_follow_the_panel_when_it_is_drawn_somewhere_else() {
    let mut panel = drawn_at(AT);
    let moved = Rect::new(10, 5, 60, 20);
    let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
    terminal.draw(|frame| panel.draw(frame, moved)).unwrap();
    let key = layout(moved.width, moved.height, View::Basic).keys[at("5")].area;
    click(&mut panel, moved.x + key.x, moved.y + key.y);
    assert_eq!(panel.calculator.input(), "5");
    let old = cells("6").0;
    click(&mut panel, old.0, old.1);
    assert_eq!(panel.calculator.input(), "5");
}

#[test]
fn a_click_on_the_line_of_the_view_changes_it_and_back() {
    let mut panel = drawn_at(AT);
    click(&mut panel, AT.x + 5, AT.y + 3);
    assert_eq!(panel.calculator.view(), View::Scientific);
    assert_eq!(panel.calculator.input(), "");
    assert_eq!(panel.ui.pressed(), None);
    // The next drawing is the new view, and the click finds what is there.
    let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
    terminal.draw(|frame| panel.draw(frame, AT)).unwrap();
    click(&mut panel, AT.x + AT.width - 1, AT.y + 3);
    assert_eq!(panel.calculator.view(), View::Basic);
}
