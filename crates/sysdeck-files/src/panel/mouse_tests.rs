//! Clicks and the wheel.

use std::{sync::Arc, time::Duration};

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

use super::{
    tests::{home, panel_on, press, pump, under},
    *,
};
use crate::fake::{MemoryFs, file};

fn event(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

/// Draws the panel, so it knows where its columns are.
fn shown(panel: &mut FilesPanel, height: u16) {
    let mut terminal = Terminal::new(TestBackend::new(120, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
}

fn click(panel: &mut FilesPanel, disk: &MemoryFs, column: u16, row: u16) {
    let left = MouseEventKind::Down(MouseButton::Left);
    assert!(panel.handle_mouse(event(left, column, row)).is_empty());
    pump(panel, disk);
}

fn wheel(panel: &mut FilesPanel, disk: &MemoryFs, down: bool) {
    let kind = if down {
        MouseEventKind::ScrollDown
    } else {
        MouseEventKind::ScrollUp
    };
    panel.handle_mouse(event(kind, 40, 3));
    pump(panel, disk);
}

/// A click on line `row` of this folder.
fn click_entry(panel: &mut FilesPanel, disk: &MemoryFs, row: u16) {
    let here = panel.areas.here;
    click(panel, disk, here.x + 2, here.y + row);
}

#[test]
fn the_panel_asks_for_the_mouse() {
    assert!(home().0.wants_mouse());
}

#[test]
fn a_click_puts_the_cursor_on_the_entry_and_goes_nowhere() {
    let (mut panel, disk) = home();
    shown(&mut panel, 10);
    click_entry(&mut panel, &disk, 3);
    assert_eq!(under(&panel), "notes.txt");
    assert_eq!(panel.folder, PathBuf::from("/home"));
}

#[test]
fn two_quick_clicks_on_a_folder_go_into_it() {
    let (mut panel, disk) = home();
    shown(&mut panel, 10);
    click_entry(&mut panel, &disk, 0);
    click_entry(&mut panel, &disk, 0);
    assert_eq!(panel.folder, PathBuf::from("/home/ana"));
}

#[test]
fn two_clicks_far_apart_in_time_or_on_different_entries_do_not() {
    let (mut panel, disk) = home();
    shown(&mut panel, 10);
    click_entry(&mut panel, &disk, 0);
    panel.last_click.as_mut().unwrap().1 -= Duration::from_secs(5);
    click_entry(&mut panel, &disk, 0);
    assert_eq!(panel.folder, PathBuf::from("/home"));
    click_entry(&mut panel, &disk, 1);
    assert_eq!(panel.folder, PathBuf::from("/home"));
}

#[test]
fn a_double_click_on_a_file_opens_nothing() {
    let (mut panel, disk) = home();
    shown(&mut panel, 10);
    click_entry(&mut panel, &disk, 3);
    click_entry(&mut panel, &disk, 3);
    assert_eq!(panel.folder, PathBuf::from("/home"));
    assert_eq!(under(&panel), "notes.txt");
}

#[test]
fn a_click_below_the_last_entry_or_outside_the_columns_does_nothing() {
    let (mut panel, disk) = home();
    shown(&mut panel, 10);
    press(&mut panel, &disk, &[crossterm::event::KeyCode::Down]);
    click_entry(&mut panel, &disk, 8);
    click(&mut panel, &disk, 5, 9);
    assert_eq!(under(&panel), "bob");
}

#[test]
fn a_click_on_a_folder_of_the_column_above_goes_there() {
    let (mut panel, disk) = home();
    shown(&mut panel, 10);
    let above = panel.areas.above;
    click(&mut panel, &disk, above.x + 2, above.y);
    assert_eq!(panel.folder, PathBuf::from("/etc"));
}

#[test]
fn a_click_on_the_folder_we_are_in_does_not_read_it_again() {
    let (mut panel, disk) = home();
    shown(&mut panel, 10);
    let before = disk.log().len();
    let above = panel.areas.above;
    click(&mut panel, &disk, above.x + 2, above.y + 1);
    assert_eq!(disk.log().len(), before);
}

#[test]
fn a_click_on_the_preview_of_a_folder_goes_into_it_and_on_a_file_does_nothing() {
    let (mut panel, disk) = home();
    shown(&mut panel, 10);
    let there = panel.areas.there;
    click(&mut panel, &disk, there.x + 2, there.y + 5);
    assert_eq!(panel.folder, PathBuf::from("/home/ana"));
    shown(&mut panel, 10);
    press(&mut panel, &disk, &[crossterm::event::KeyCode::Char('j')]);
    let there = panel.areas.there;
    click(&mut panel, &disk, there.x + 2, there.y);
    assert_eq!(panel.folder, PathBuf::from("/home/ana"));
}

#[test]
fn the_wheel_moves_the_cursor_three_entries_and_stops_at_both_ends() {
    let (mut panel, disk) = home();
    shown(&mut panel, 10);
    wheel(&mut panel, &disk, true);
    assert_eq!(under(&panel), "notes.txt");
    wheel(&mut panel, &disk, true);
    assert_eq!(under(&panel), "notes.txt");
    wheel(&mut panel, &disk, false);
    wheel(&mut panel, &disk, false);
    assert_eq!(under(&panel), "ana");
}

#[test]
fn while_a_line_is_typed_the_mouse_is_ignored() {
    let (mut panel, disk) = home();
    shown(&mut panel, 10);
    press(&mut panel, &disk, &[crossterm::event::KeyCode::Char('/')]);
    click_entry(&mut panel, &disk, 3);
    wheel(&mut panel, &disk, true);
    assert_eq!(under(&panel), "ana");
}

#[test]
fn a_click_on_a_scrolled_list_picks_the_entry_that_is_drawn_there() {
    let many: Vec<_> = (0..30).map(|n| file(&format!("f{n:02}"), 1)).collect();
    let disk = Arc::new(MemoryFs::default().folder("/d", many));
    let mut panel = panel_on(&disk, "/d");
    press(&mut panel, &disk, &[crossterm::event::KeyCode::End]);
    shown(&mut panel, 8);
    click_entry(&mut panel, &disk, 0);
    assert_eq!(under(&panel), format!("f{:02}", 30 - 6));
}
