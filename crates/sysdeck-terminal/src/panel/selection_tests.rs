//! Selecting text with the mouse, which is copied when the button comes up.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal as Backend, backend::TestBackend, buffer::Buffer};
use sysdeck_panel::{PanelView, palette};

use super::tests::{command, opened, output_of, press, text};
use crate::pump::Kind;

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

fn down(terminal: &mut super::Terminal, column: u16, row: u16) {
    terminal.handle_mouse(mouse(MouseEventKind::Down(MouseButton::Left), column, row));
}

fn drag(terminal: &mut super::Terminal, column: u16, row: u16) {
    terminal.handle_mouse(mouse(MouseEventKind::Drag(MouseButton::Left), column, row));
}

fn up(terminal: &mut super::Terminal, column: u16, row: u16) {
    terminal.handle_mouse(mouse(MouseEventKind::Up(MouseButton::Left), column, row));
}

/// Presses at `from`, drags to `to` and lets go.
fn select(terminal: &mut super::Terminal, from: (u16, u16), to: (u16, u16)) {
    down(terminal, from.0, from.1);
    drag(terminal, to.0, to.1);
    up(terminal, to.0, to.1);
}

fn buffer(terminal: &mut super::Terminal, width: u16, height: u16) -> Buffer {
    let mut backend = Backend::new(TestBackend::new(width, height)).unwrap();
    backend.draw(|f| terminal.draw(f, f.area())).unwrap();
    backend.backend().buffer().clone()
}

fn marked(buffer: &Buffer, x: u16, y: u16) -> bool {
    buffer[(x, y)].bg == palette::accent()
}

/// What the panel asks the shell to put on the clipboard.
fn copied(terminal: &mut super::Terminal) -> Option<String> {
    terminal.take_clipboard()
}

/// A terminal with one pane that printed `hello world`, drawn 40 by 5.
fn hello() -> super::Terminal {
    let (mut terminal, _) = opened();
    output_of(&mut terminal, 1, 1, Kind::Output(b"hello world".to_vec()));
    text(&mut terminal, 40, 5);
    terminal
}

/// A selection of `hello` that the button is still holding.
fn hello_held() -> super::Terminal {
    let mut terminal = hello();
    down(&mut terminal, 0, 0);
    drag(&mut terminal, 4, 0);
    assert!(marked(&buffer(&mut terminal, 40, 5), 0, 0));
    terminal
}

#[test]
fn dragging_marks_the_text_and_letting_go_copies_it() {
    let mut terminal = hello();
    down(&mut terminal, 0, 0);
    drag(&mut terminal, 4, 0);
    let screen = buffer(&mut terminal, 40, 5);
    assert!((0..=4).all(|x| marked(&screen, x, 0)));
    assert!(!marked(&screen, 5, 0));
    assert_eq!(copied(&mut terminal), None, "not before the button is up");
    up(&mut terminal, 4, 0);
    assert_eq!(copied(&mut terminal).as_deref(), Some("hello"));
}

#[test]
fn the_selection_is_dropped_once_copied_and_is_handed_over_once() {
    let mut terminal = hello();
    select(&mut terminal, (0, 0), (4, 0));
    assert!(copied(&mut terminal).is_some());
    assert_eq!(copied(&mut terminal), None);
    assert!(!marked(&buffer(&mut terminal, 40, 5), 2, 0));
}

#[test]
fn a_selection_made_backwards_copies_the_same_way() {
    let mut terminal = hello();
    select(&mut terminal, (10, 0), (6, 0));
    assert_eq!(copied(&mut terminal).as_deref(), Some("world"));
}

#[test]
fn a_selection_over_several_lines_copies_them_all() {
    let (mut terminal, _) = opened();
    output_of(
        &mut terminal,
        1,
        1,
        Kind::Output(b"one\r\ntwo\r\nthree".to_vec()),
    );
    text(&mut terminal, 40, 5);
    select(&mut terminal, (1, 0), (2, 2));
    assert_eq!(copied(&mut terminal).as_deref(), Some("ne\ntwo\nthr"));
}

#[test]
fn a_click_without_moving_copies_nothing_and_keeps_what_was_on_the_clipboard() {
    let mut terminal = hello();
    select(&mut terminal, (0, 0), (4, 0));
    assert!(copied(&mut terminal).is_some());
    down(&mut terminal, 8, 0);
    up(&mut terminal, 8, 0);
    assert_eq!(copied(&mut terminal), None);
    assert!(
        !marked(&buffer(&mut terminal, 40, 5), 2, 0),
        "the old one is gone"
    );
    assert!(!marked(&buffer(&mut terminal, 40, 5), 8, 0));
}

#[test]
fn moving_or_letting_go_with_no_button_held_changes_nothing() {
    let mut terminal = hello();
    select(&mut terminal, (0, 0), (2, 0));
    assert_eq!(copied(&mut terminal).as_deref(), Some("hel"));
    drag(&mut terminal, 8, 0);
    up(&mut terminal, 8, 0);
    assert_eq!(
        copied(&mut terminal),
        None,
        "a stray button up copies nothing"
    );
    let screen = buffer(&mut terminal, 40, 5);
    assert!(!marked(&screen, 2, 0) && !marked(&screen, 5, 0));
}

#[test]
fn a_drag_that_leaves_the_pane_keeps_selecting_up_to_its_border() {
    let mut terminal = hello();
    select(&mut terminal, (6, 0), (500, 0));
    assert_eq!(copied(&mut terminal).as_deref(), Some("world"));
}

#[test]
fn the_cells_are_counted_from_the_pane_not_from_the_screen() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    output_of(&mut terminal, 2, 1, Kind::Output(b"abcdefgh".to_vec()));
    text(&mut terminal, 40, 6);
    // The right pane starts at column 20 with a border: its text is at (21, 1).
    select(&mut terminal, (22, 1), (24, 1));
    assert_eq!(copied(&mut terminal).as_deref(), Some("bcd"));
}

#[test]
fn a_drag_to_the_left_of_the_pane_selects_from_its_first_column() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    output_of(&mut terminal, 2, 1, Kind::Output(b"abcdefgh".to_vec()));
    text(&mut terminal, 40, 6);
    select(&mut terminal, (23, 1), (3, 0));
    assert_eq!(copied(&mut terminal).as_deref(), Some("abc"));
}

#[test]
fn the_border_counts_as_the_last_column_of_the_pane() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    output_of(
        &mut terminal,
        2,
        1,
        Kind::Output(b"abcdefghijklmnopqr".to_vec()),
    );
    text(&mut terminal, 40, 6);
    // The text of the right pane fills columns 21 to 38; the border is at 39.
    select(&mut terminal, (38, 1), (39, 1));
    assert_eq!(copied(&mut terminal), None, "the same cell");
    select(&mut terminal, (39, 1), (36, 1));
    assert_eq!(copied(&mut terminal).as_deref(), Some("pqr"));
}

#[test]
fn a_drag_below_the_pane_selects_down_to_its_last_row() {
    let (mut terminal, _) = opened();
    output_of(&mut terminal, 1, 1, Kind::Output(b"a\r\nb\r\nc".to_vec()));
    text(&mut terminal, 40, 3);
    select(&mut terminal, (0, 0), (0, 90));
    assert_eq!(copied(&mut terminal).as_deref(), Some("a\nb\nc"));
}

#[test]
fn pressing_in_another_pane_drops_the_selection_of_the_first_and_moves_the_focus() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    output_of(&mut terminal, 1, 1, Kind::Output(b"left text".to_vec()));
    text(&mut terminal, 40, 6);
    down(&mut terminal, 1, 1);
    drag(&mut terminal, 5, 1);
    assert!(marked(&buffer(&mut terminal, 40, 6), 2, 1));
    up(&mut terminal, 5, 1);
    assert!(copied(&mut terminal).is_some());
    down(&mut terminal, 30, 2);
    up(&mut terminal, 30, 2);
    assert!(!marked(&buffer(&mut terminal, 40, 6), 2, 1));
    assert_eq!(terminal.workspace.focused_id(), Some(2));
    assert_eq!(copied(&mut terminal), None);
}

#[test]
fn the_selection_survives_the_program_printing() {
    let mut terminal = hello_held();
    output_of(&mut terminal, 1, 1, Kind::Output(b"!".to_vec()));
    assert!(marked(&buffer(&mut terminal, 40, 5), 0, 0));
    up(&mut terminal, 4, 0);
    assert_eq!(copied(&mut terminal).as_deref(), Some("hello"));
}

#[test]
fn the_selection_goes_when_the_user_types() {
    let mut terminal = hello_held();
    press(&mut terminal, KeyCode::Char('x'), KeyModifiers::NONE);
    assert!(!marked(&buffer(&mut terminal, 40, 5), 0, 0));
}

#[test]
fn the_selection_stays_on_its_text_when_the_history_moves() {
    let mut terminal = hello_held();
    output_of(
        &mut terminal,
        1,
        1,
        Kind::Output(b"\r\n\r\n\r\n\r\n\r\n\r\nx".to_vec()),
    );
    terminal.handle_mouse(mouse(MouseEventKind::ScrollUp, 2, 0));
    up(&mut terminal, 4, 0);
    assert_eq!(copied(&mut terminal).as_deref(), Some("hello"));
}

#[test]
fn dragging_past_the_bottom_scrolls_the_history_and_copies_it_all() {
    let (mut terminal, _) = opened();
    let numbered: String = (0..20).map(|n| format!("l{n:02}\r\n")).collect();
    output_of(&mut terminal, 1, 1, Kind::Output(numbered.into_bytes()));
    text(&mut terminal, 40, 5);
    for _ in 0..3 {
        terminal.handle_mouse(mouse(MouseEventKind::ScrollUp, 2, 0));
    }
    down(&mut terminal, 0, 0);
    for _ in 0..8 {
        drag(&mut terminal, 2, 9);
    }
    up(&mut terminal, 2, 9);
    let copied = copied(&mut terminal).unwrap();
    assert!(copied.contains("l19"), "{copied}");
    assert!(copied.lines().count() > 5, "{copied}");
}

#[test]
fn the_selection_goes_when_the_pane_changes_size() {
    let mut terminal = hello_held();
    assert!(!marked(&buffer(&mut terminal, 30, 5), 0, 0));
}

#[test]
fn a_pane_without_a_running_program_selects_nothing() {
    let (mut terminal, _) = opened();
    output_of(&mut terminal, 1, 1, Kind::Ended);
    text(&mut terminal, 40, 3);
    select(&mut terminal, (0, 0), (4, 0));
    assert_eq!(copied(&mut terminal), None);
}

#[test]
fn a_press_outside_every_pane_selects_nothing_and_the_drag_after_it_neither() {
    let mut terminal = hello();
    select(&mut terminal, (50, 30), (60, 30));
    assert_eq!(copied(&mut terminal), None);
}

#[test]
fn a_double_click_copies_the_word_under_the_pointer() {
    let mut terminal = hello();
    for _ in 0..2 {
        down(&mut terminal, 7, 0);
        up(&mut terminal, 7, 0);
    }
    assert_eq!(copied(&mut terminal).as_deref(), Some("world"));
}
