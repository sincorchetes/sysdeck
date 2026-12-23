#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use crossterm::event::{KeyEventKind, KeyEventState, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::keypad::{KEYS, key_of};
use crate::layout::layout;
use crate::state::View;
use crate::ui::Zone;

/// Where the panel is: not at the corner, and wide enough for the two blocks side by side.
const AT: Rect = Rect::new(2, 1, 70, 24);

fn at(label: &str) -> usize {
    (0..KEYS)
        .find(|&index| key_of(index).unwrap().label == label)
        .unwrap()
}

fn draw(panel: &mut CalcPanel) {
    let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
    terminal.draw(|frame| panel.draw(frame, AT)).unwrap();
}

fn key(panel: &mut CalcPanel, code: KeyCode) {
    let event = KeyEvent {
        code,
        modifiers: KeyModifiers::NONE,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    };
    panel.handle_key_event(event, Focus::Work);
    // The shell draws after each event: the drawing is what the next one looks up.
    draw(panel);
}

fn click(panel: &mut CalcPanel, column: u16, row: u16) {
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    panel.handle_mouse(event);
    draw(panel);
}

fn scientific_panel() -> CalcPanel {
    let mut panel = CalcPanel::new(DecimalMark::Dot);
    draw(&mut panel);
    key(&mut panel, KeyCode::F(2));
    assert_eq!(panel.calculator.view(), View::Scientific);
    panel
}

fn click_key(panel: &mut CalcPanel, label: &str) {
    let area = layout(AT.width, AT.height, View::Scientific).keys[at(label)].area;
    click(panel, AT.x + area.x, AT.y + area.y);
}

#[test]
fn f2_lights_the_view_key_and_the_next_drawing_has_the_scientific_block() {
    let panel = scientific_panel();
    assert_eq!(panel.ui.pressed(), Some(at("Sci")));
    assert_eq!(panel.ui.hit(AT.x, AT.y + 3), Some(crate::layout::Hit::View));
}

#[test]
fn a_click_on_a_function_types_it_and_a_click_on_equals_calculates() {
    let mut panel = scientific_panel();
    for label in ["sqrt", "1", "6", ")", "="] {
        click_key(&mut panel, label);
    }
    assert_eq!(panel.calculator.on_show(), Some("4"));
    click_key(&mut panel, "π");
    assert_eq!(panel.calculator.input(), "pi");
    assert_eq!(panel.ui.selected(), at("π"));
}

#[test]
fn the_angle_and_memory_keys_work_when_clicked() {
    let mut panel = scientific_panel();
    click_key(&mut panel, "DEG");
    assert_eq!(panel.calculator.angle(), crate::Angle::Radians);
    for label in ["8", "M+"] {
        click_key(&mut panel, label);
    }
    assert_eq!(panel.calculator.memory_shown().as_deref(), Some("8"));
    click_key(&mut panel, "MC");
    assert_eq!(panel.calculator.memory_shown(), None);
}

#[test]
fn the_view_key_and_the_line_of_the_view_go_back_to_the_basic_view() {
    let mut panel = scientific_panel();
    click_key(&mut panel, "Sci");
    assert_eq!(panel.calculator.view(), View::Basic);
    // A click on the line of the view changes it, over the whole line.
    click(&mut panel, AT.x + 3, AT.y + 3);
    assert_eq!(panel.calculator.view(), View::Scientific);
    click(&mut panel, AT.x + AT.width - 1, AT.y + 3);
    assert_eq!(panel.calculator.view(), View::Basic);
}

#[test]
fn the_arrows_cross_from_the_basic_block_to_the_scientific_one() {
    let mut panel = scientific_panel();
    key(&mut panel, KeyCode::Tab);
    assert_eq!(panel.ui.zone(), Zone::Keypad);
    // The first key is `C`, at the left of the basic block: the key at its left is the last of the first row
    // of the scientific one.
    assert_eq!(panel.ui.selected(), 0);
    key(&mut panel, KeyCode::Left);
    assert_eq!(panel.ui.selected(), at("acos"));
    key(&mut panel, KeyCode::Enter);
    assert_eq!(panel.calculator.input(), "acos(");
    key(&mut panel, KeyCode::Right);
    assert_eq!(panel.ui.selected(), 0);
    key(&mut panel, KeyCode::Down);
    key(&mut panel, KeyCode::Left);
    assert_eq!(panel.ui.selected(), at("sqrt"));
}

#[test]
fn the_shortcuts_light_the_keys_that_say_the_same() {
    let mut panel = scientific_panel();
    let control = |panel: &mut CalcPanel, c: char| {
        let event = KeyEvent {
            code: KeyCode::Char(c),
            modifiers: KeyModifiers::CONTROL,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        };
        panel.handle_key_event(event, Focus::Work);
    };
    control(&mut panel, 't');
    assert_eq!(panel.ui.pressed(), Some(at("DEG")));
    control(&mut panel, 'p');
    assert_eq!(panel.ui.pressed(), Some(at("M+")));
    key(&mut panel, KeyCode::Char('e'));
    assert_eq!(panel.ui.pressed(), Some(at("e")));
}

#[test]
fn going_back_to_the_basic_view_with_a_scientific_key_selected_selects_equals() {
    let mut panel = scientific_panel();
    click_key(&mut panel, "sin");
    assert_eq!(panel.ui.selected(), at("sin"));
    key(&mut panel, KeyCode::F(2));
    assert_eq!(panel.calculator.view(), View::Basic);
    assert_eq!(panel.ui.selected(), at("="));
    // And the arrows, when the keys have them, move from there.
    key(&mut panel, KeyCode::Tab);
    key(&mut panel, KeyCode::Left);
    assert_eq!(panel.ui.selected(), at("⌫"));
}

#[test]
fn where_the_scientific_block_does_not_fit_the_basic_keys_are_the_ones_that_answer() {
    let mut panel = CalcPanel::new(DecimalMark::Dot);
    let narrow = Rect::new(0, 0, 40, 12);
    let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
    terminal.draw(|frame| panel.draw(frame, narrow)).unwrap();
    panel.handle_key_event(
        KeyEvent {
            code: KeyCode::F(2),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        },
        Focus::Work,
    );
    terminal.draw(|frame| panel.draw(frame, narrow)).unwrap();
    assert_eq!(panel.calculator.view(), View::Scientific);
    // `sin` is not a key here: a click where the basic `7` is types a 7.
    let seven = layout(40, 12, View::Scientific).keys[at("7")].area;
    panel.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: seven.x,
        row: seven.y,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(panel.calculator.input(), "7");
}
