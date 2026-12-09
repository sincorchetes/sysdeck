//! What a click does in the shell: the module list, the keys of the help line and the focus.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    fake::{SharedLog, fake},
    ui,
};

fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

fn click(column: u16, row: u16) -> MouseEvent {
    mouse(MouseEventKind::Down(MouseButton::Left), column, row)
}

/// Three panels, drawn once so the shell knows where everything is.
fn drawn() -> (App, [SharedLog; 3]) {
    let (a, log_a) = fake("a");
    let (b, log_b) = fake("b");
    let (c, log_c) = fake("c");
    let mut app = App::with_panels(vec![a, b, c]);
    draw(&mut app);
    (app, [log_a, log_b, log_c])
}

fn draw(app: &mut App) {
    let mut term = Terminal::new(TestBackend::new(100, 12)).unwrap();
    term.draw(|f| ui::draw(f, app, "clock")).unwrap();
}

/// Where the key `code` is drawn in the help line.
fn hint(app: &App, code: KeyCode) -> (u16, u16) {
    let region = app
        .hits
        .regions
        .iter()
        .find(|region| region.keys == [code])
        .unwrap_or_else(|| panic!("no hint for {code:?}"));
    (region.area.x, region.area.y)
}

#[test]
fn a_click_on_a_module_chooses_it_and_gives_it_the_focus() {
    let (mut app, [_, log_b, _]) = drawn();

    // The first row of the list is under the border, so the second module is on row 2.
    let jobs = app.handle_mouse(click(3, 2));

    assert_eq!(app.selected(), 1);
    assert_eq!(app.focus(), Focus::Work);
    assert_eq!(jobs.len(), 1, "its first visit starts its work");
    assert_eq!(log_b.borrow().opened, 1);
}

#[test]
fn a_second_click_on_the_same_module_does_not_open_it_again() {
    let (mut app, [_, log_b, _]) = drawn();

    app.handle_mouse(click(3, 2));
    let jobs = app.handle_mouse(click(3, 2));

    assert!(jobs.is_empty());
    assert_eq!(log_b.borrow().opened, 1);
}

#[test]
fn a_click_below_the_last_module_chooses_nothing() {
    let (mut app, _) = drawn();

    app.handle_mouse(click(3, 8));

    assert_eq!(app.selected(), 0);
    assert_eq!(app.focus(), Focus::Sidebar);
}

#[test]
fn a_click_on_a_key_of_the_help_line_presses_it() {
    let (mut app, _) = drawn();
    let (x, y) = hint(&app, KeyCode::Char('b'));

    app.handle_mouse(click(x, y));

    assert!(app.is_folded(), "b folds the module list");
}

#[test]
fn a_click_on_quit_quits() {
    let (mut app, _) = drawn();
    let (x, y) = hint(&app, KeyCode::Char('q'));

    app.handle_mouse(click(x, y));

    assert!(app.should_quit);
}

#[test]
fn the_help_line_of_a_panel_with_no_keys_has_nothing_to_click() {
    let (mut app, _) = drawn();
    app.handle_key(KeyCode::Enter);
    draw(&mut app);

    assert_eq!(app.focus(), Focus::Work);
    assert!(
        app.hits.regions.is_empty(),
        "the fake panel's help has no keys"
    );
}

#[test]
fn a_click_in_the_work_area_gives_it_the_focus() {
    let (mut app, _) = drawn();

    app.handle_mouse(click(40, 3));

    assert_eq!(app.focus(), Focus::Work);
}

#[test]
fn a_click_in_the_work_area_reaches_a_panel_that_asks_for_the_mouse() {
    let (mut app, [log_a, _, _]) = drawn();
    log_a.borrow_mut().mouse_wanted = true;

    app.handle_mouse(click(40, 3));

    assert_eq!(log_a.borrow().mice, [click(40, 3)]);
}

#[test]
fn other_buttons_and_movements_do_not_choose_anything() {
    let (mut app, _) = drawn();
    let (x, y) = hint(&app, KeyCode::Char('q'));

    for kind in [
        MouseEventKind::Down(MouseButton::Right),
        MouseEventKind::Up(MouseButton::Left),
        MouseEventKind::Moved,
        MouseEventKind::ScrollDown,
    ] {
        app.handle_mouse(mouse(kind, x, y));
    }
    app.handle_mouse(mouse(MouseEventKind::Down(MouseButton::Right), 3, 2));

    assert!(!app.should_quit);
    assert_eq!(app.selected(), 0);
}

#[test]
fn nothing_is_clicked_under_the_help_modal() {
    let (mut app, _) = drawn();
    app.handle_key(KeyCode::Char('?'));

    app.handle_mouse(click(3, 2));

    assert_eq!(app.selected(), 0);
}

#[test]
fn the_dashboard_captures_the_mouse_for_the_shell_whatever_the_panel_asks() {
    let (mut app, _) = drawn();

    assert!(app.captures_mouse());
    assert!(!app.wants_mouse(), "the panel itself asks for nothing");

    app.handle_key(KeyCode::Char('?'));
    assert!(!app.captures_mouse(), "released under the help modal");
}

#[test]
fn without_panels_there_is_nothing_to_capture_it_for() {
    assert!(!App::with_panels(vec![]).captures_mouse());
}

#[test]
fn a_panel_shown_alone_asks_for_the_mouse_itself() {
    let (panel, log) = fake("terminal");
    let mut app = App::with_panels(vec![panel]);
    app.start_as_terminal();

    assert!(!app.captures_mouse());
    log.borrow_mut().mouse_wanted = true;
    assert!(app.captures_mouse());
}
