//! Opening the web address under the pointer with Ctrl and a click.

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use sysdeck_panel::PanelView;

use super::tests::{Shared, opened, output_of, text};
use crate::pump::Kind;

const LINE: &[u8] = b"docs at https://example.org/guide, thanks";

fn click(terminal: &mut super::Terminal, modifiers: KeyModifiers, column: u16, row: u16) {
    terminal.handle_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers,
    });
}

/// A terminal that printed `LINE` on its first row, with a tab bar above, drawn 60 by 6.
fn shown(output: &[u8]) -> (super::Terminal, Shared) {
    let (mut terminal, record) = opened();
    output_of(&mut terminal, 1, 1, Kind::Output(output.to_vec()));
    text(&mut terminal, 60, 6);
    (terminal, record)
}

/// The row of the first line of the screen: the bar of tabs is above it.
fn first_row(terminal: &mut super::Terminal) -> u16 {
    (0..6)
        .find(|row| {
            text(terminal, 60, 6)
                .lines()
                .nth(usize::from(*row))
                .is_some_and(|line| line.contains("docs at"))
        })
        .expect("the first line is drawn")
}

#[test]
fn control_and_a_click_on_an_address_opens_it() {
    let (mut terminal, record) = shown(LINE);
    let row = first_row(&mut terminal);
    click(&mut terminal, KeyModifiers::CONTROL, 12, row);
    assert_eq!(
        record.lock().unwrap().opened,
        ["https://example.org/guide".to_string()]
    );
}

#[test]
fn a_click_without_control_only_selects_and_never_opens() {
    let (mut terminal, record) = shown(LINE);
    let row = first_row(&mut terminal);
    click(&mut terminal, KeyModifiers::NONE, 12, row);
    click(&mut terminal, KeyModifiers::SHIFT, 12, row);
    assert!(record.lock().unwrap().opened.is_empty());
}

#[test]
fn control_and_a_click_elsewhere_opens_nothing() {
    let (mut terminal, record) = shown(LINE);
    let row = first_row(&mut terminal);
    click(&mut terminal, KeyModifiers::CONTROL, 1, row);
    click(&mut terminal, KeyModifiers::CONTROL, 12, row + 3);
    click(&mut terminal, KeyModifiers::CONTROL, 59, row);
    assert!(record.lock().unwrap().opened.is_empty());
}

#[test]
fn what_is_not_a_web_address_is_not_opened() {
    let (mut terminal, record) = shown(b"docs at file:///etc/passwd and ftp://a.io");
    let row = first_row(&mut terminal);
    for column in [12, 35] {
        click(&mut terminal, KeyModifiers::CONTROL, column, row);
    }
    assert!(record.lock().unwrap().opened.is_empty());
}

#[test]
fn the_click_that_opens_an_address_selects_nothing() {
    let (mut terminal, _) = shown(LINE);
    let row = first_row(&mut terminal);
    click(&mut terminal, KeyModifiers::CONTROL, 12, row);
    terminal.handle_mouse(MouseEvent {
        kind: MouseEventKind::Up(MouseButton::Left),
        column: 12,
        row,
        modifiers: KeyModifiers::CONTROL,
    });
    assert_eq!(terminal.take_clipboard(), None);
}
