//! The mouse: a click gives the focus to a pane, the wheel moves the history of the
//! pane under the pointer.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use sysdeck_panel::PanelView;

use super::tests::{command, opened, output, output_of, terminal, text};
use crate::pump::Kind;

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

fn click(terminal: &mut super::Terminal, column: u16, row: u16) -> usize {
    let down = mouse(MouseEventKind::Down(MouseButton::Left), column, row);
    terminal.handle_mouse(down).len()
}

fn wheel(terminal: &mut super::Terminal, up: bool, column: u16, row: u16) {
    let kind = if up {
        MouseEventKind::ScrollUp
    } else {
        MouseEventKind::ScrollDown
    };
    terminal.handle_mouse(mouse(kind, column, row));
}

fn numbered(pane: u32, lines: usize) -> Kind {
    let text: String = (0..lines).map(|n| format!("p{pane}r{n}\r\n")).collect();
    Kind::Output(text.into_bytes())
}

/// The left and the right half of a screen drawn 40 columns wide.
fn halves(screen: &str) -> (String, String) {
    let cut = |keep_left: bool| {
        screen
            .lines()
            .map(|line| {
                let chars = line.chars();
                if keep_left {
                    chars.take(20).collect::<String>()
                } else {
                    chars.skip(20).collect::<String>()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    (cut(true), cut(false))
}

#[test]
fn the_panel_wants_the_mouse_once_it_is_open() {
    let (mut terminal, _) = terminal(true);
    assert!(!terminal.wants_mouse());
    terminal.on_open();
    assert!(terminal.wants_mouse());
}

#[test]
fn a_click_gives_the_focus_to_the_pane_under_the_pointer() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    text(&mut terminal, 40, 6);
    assert_eq!(terminal.workspace.focused_id(), Some(2));
    assert_eq!(click(&mut terminal, 5, 2), 0);
    assert_eq!(terminal.workspace.focused_id(), Some(1));
    click(&mut terminal, 30, 2);
    assert_eq!(terminal.workspace.focused_id(), Some(2));
}

#[test]
fn only_the_left_button_pressed_moves_the_focus() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    text(&mut terminal, 40, 6);
    for kind in [
        MouseEventKind::Down(MouseButton::Right),
        MouseEventKind::Up(MouseButton::Left),
        MouseEventKind::Moved,
    ] {
        terminal.handle_mouse(mouse(kind, 5, 2));
    }
    assert_eq!(terminal.workspace.focused_id(), Some(2));
}

#[test]
fn a_click_outside_every_pane_changes_nothing() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    text(&mut terminal, 40, 6);
    let focused = terminal.workspace.focused_id();
    click(&mut terminal, 39, 20);
    assert_eq!(terminal.workspace.focused_id(), focused);
}

#[test]
fn the_mouse_before_the_first_draw_is_harmless() {
    let (mut terminal, _) = opened();
    click(&mut terminal, 1, 1);
    wheel(&mut terminal, true, 1, 1);
    assert_eq!(terminal.workspace.focused_id(), Some(1));
}

#[test]
fn the_wheel_moves_the_history_three_lines_a_notch() {
    let (mut terminal, _) = opened();
    output_of(&mut terminal, 1, 1, numbered(1, 60));
    let live = text(&mut terminal, 20, 5);
    wheel(&mut terminal, true, 2, 2);
    let one_up = text(&mut terminal, 20, 5);
    assert_ne!(one_up, live);
    assert!(!one_up.contains("p1r59"), "{one_up}");
    assert!(one_up.contains("p1r56"), "{one_up}");
    wheel(&mut terminal, true, 2, 2);
    assert!(text(&mut terminal, 20, 5).contains("p1r53"));
    wheel(&mut terminal, false, 2, 2);
    assert_eq!(text(&mut terminal, 20, 5), one_up);
    wheel(&mut terminal, false, 2, 2);
    assert_eq!(text(&mut terminal, 20, 5), live);
}

#[test]
fn the_wheel_moves_the_pane_under_the_pointer_not_the_focused_one() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    output_of(&mut terminal, 1, 1, numbered(1, 60));
    output_of(&mut terminal, 2, 1, numbered(2, 60));
    let live = halves(&text(&mut terminal, 40, 6));
    wheel(&mut terminal, true, 5, 2);
    let moved = halves(&text(&mut terminal, 40, 6));
    assert_ne!(moved.0, live.0, "the left pane moved");
    assert_eq!(moved.1, live.1, "the focused one did not");
    assert_eq!(terminal.workspace.focused_id(), Some(2));
}

#[test]
fn dragging_the_border_between_two_panes_resizes_them() {
    let (mut terminal, record) = opened();
    command(&mut terminal, KeyCode::Char('|'));
    text(&mut terminal, 40, 6);
    for kind in [
        MouseEventKind::Down(MouseButton::Left),
        MouseEventKind::Drag(MouseButton::Left),
    ] {
        let column = if matches!(kind, MouseEventKind::Down(_)) {
            20
        } else {
            30
        };
        terminal.handle_mouse(mouse(kind, column, 2));
    }
    terminal.handle_mouse(mouse(MouseEventKind::Up(MouseButton::Left), 30, 2));
    record.lock().unwrap().resizes.clear();
    text(&mut terminal, 40, 6);
    let widths: Vec<u16> = record
        .lock()
        .unwrap()
        .resizes
        .iter()
        .map(|s| s.cols)
        .collect();
    assert_eq!(widths, [28, 8]);
    assert_eq!(terminal.take_clipboard(), None);
    assert_eq!(terminal.workspace.focused_id(), Some(2));
}

#[test]
fn the_wheel_on_a_program_that_ended_does_nothing() {
    let (mut terminal, _) = opened();
    output(&mut terminal, 1, Kind::Ended);
    text(&mut terminal, 40, 3);
    wheel(&mut terminal, true, 2, 1);
    assert!(text(&mut terminal, 40, 3).contains("ended"));
}

#[test]
fn a_click_on_a_label_of_the_bar_shows_that_tab() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    text(&mut terminal, 40, 5);
    assert_eq!(terminal.workspace.active_tab(), 1);
    click(&mut terminal, 1, 0);
    assert_eq!(terminal.workspace.active_tab(), 0);
    click(&mut terminal, 4, 0);
    assert_eq!(terminal.workspace.active_tab(), 1);
}

#[test]
fn a_click_past_the_labels_or_below_the_bar_keeps_the_tab() {
    let (mut terminal, _) = opened();
    command(&mut terminal, KeyCode::Char('c'));
    text(&mut terminal, 40, 5);
    click(&mut terminal, 30, 0);
    click(&mut terminal, 1, 2);
    assert_eq!(terminal.workspace.active_tab(), 1);
}
