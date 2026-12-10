//! The mouse over a program that asked for it: it is told, unless `Alt` is held.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use sysdeck_panel::PanelView;

use super::tests::{Shared, command, opened, output_of, text};
use crate::pump::Kind;

const DOWN: MouseEventKind = MouseEventKind::Down(MouseButton::Left);
const DRAG: MouseEventKind = MouseEventKind::Drag(MouseButton::Left);
const UP: MouseEventKind = MouseEventKind::Up(MouseButton::Left);
/// Every motion, in the SGR form: what a program with panels of its own asks for.
const ASKS: &[u8] = b"hello\x1b[?1003h\x1b[?1006h";

fn send(terminal: &mut super::Terminal, kind: MouseEventKind, at: (u16, u16), alt: bool) {
    let modifiers = if alt {
        KeyModifiers::ALT
    } else {
        KeyModifiers::NONE
    };
    terminal.handle_mouse(MouseEvent {
        kind,
        column: at.0,
        row: at.1,
        modifiers,
    });
}

fn written(record: &Shared) -> String {
    String::from_utf8(record.lock().unwrap().written.clone()).unwrap()
}

/// A terminal 20 by 5 whose program asked for the mouse.
fn asking() -> (super::Terminal, Shared) {
    let (mut terminal, record) = opened();
    output_of(&mut terminal, 1, 1, Kind::Output(ASKS.to_vec()));
    text(&mut terminal, 20, 5);
    (terminal, record)
}

#[test]
fn a_program_that_asked_is_told_and_nothing_is_selected() {
    let (mut terminal, record) = asking();
    send(&mut terminal, DOWN, (0, 0), false);
    send(&mut terminal, DRAG, (4, 0), false);
    send(&mut terminal, UP, (4, 0), false);
    assert_eq!(written(&record), "\x1b[<0;1;1M\x1b[<32;5;1M\x1b[<0;5;1m");
    assert_eq!(terminal.take_clipboard(), None);
}

#[test]
fn the_wheel_and_moves_go_to_the_program_too() {
    let (mut terminal, record) = asking();
    send(&mut terminal, MouseEventKind::ScrollUp, (1, 1), false);
    send(&mut terminal, MouseEventKind::Moved, (2, 1), false);
    assert_eq!(written(&record), "\x1b[<64;2;2M\x1b[<35;3;2M");
}

#[test]
fn a_button_held_outside_the_pane_is_reported_at_its_edge() {
    let (mut terminal, record) = asking();
    send(&mut terminal, DOWN, (0, 0), false);
    send(&mut terminal, UP, (50, 50), false);
    assert_eq!(written(&record), "\x1b[<0;1;1M\x1b[<0;20;5m");
}

#[test]
fn with_alt_the_mouse_selects_and_the_program_is_not_told() {
    let (mut terminal, record) = asking();
    send(&mut terminal, DOWN, (0, 0), true);
    send(&mut terminal, DRAG, (4, 0), true);
    send(&mut terminal, UP, (4, 0), true);
    assert_eq!(written(&record), "");
    assert_eq!(terminal.take_clipboard().as_deref(), Some("hello"));
}

#[test]
fn a_program_that_did_not_ask_is_told_nothing() {
    let (mut terminal, record) = opened();
    text(&mut terminal, 20, 5);
    send(&mut terminal, DOWN, (0, 0), false);
    send(&mut terminal, UP, (0, 0), false);
    assert_eq!(written(&record), "");
}

#[test]
fn a_click_on_another_pane_that_asked_gives_it_the_focus() {
    let (mut terminal, record) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    output_of(&mut terminal, 1, 1, Kind::Output(ASKS.to_vec()));
    text(&mut terminal, 40, 6);
    send(&mut terminal, DOWN, (5, 2), false);
    assert_eq!(terminal.workspace.focused_id(), Some(1));
    assert_eq!(written(&record), "\x1b[<0;5;2M");
}
