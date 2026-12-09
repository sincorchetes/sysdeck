//! The calendar in the shell: opened from the clock or with `c`, and what a click does to it.

use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use jiff::ToSpan;
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{fake::fake, ui};

const WIDTH: u16 = 100;
const HEIGHT: u16 = 24;

fn click(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

fn draw(app: &mut App) {
    let mut term = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    term.draw(|f| ui::draw(f, app, "clock")).unwrap();
}

fn app() -> App {
    let (panel, _) = fake("a");
    let mut app = App::with_panels(vec![panel]);
    draw(&mut app);
    app
}

/// A click on the clock, which is at the right end of the last row.
fn open(app: &mut App) {
    app.handle_mouse(click(WIDTH - 2, HEIGHT - 1));
    draw(app);
}

#[test]
fn a_click_on_the_clock_opens_the_calendar_and_another_outside_it_closes_it() {
    let mut app = app();
    assert!(!app.calendar().is_open());

    open(&mut app);
    assert!(app.calendar().is_open());

    app.handle_mouse(click(2, 2));
    assert!(!app.calendar().is_open());
}

#[test]
fn a_click_on_the_clock_again_closes_it() {
    let mut app = app();
    open(&mut app);

    app.handle_mouse(click(WIDTH - 2, HEIGHT - 1));

    assert!(!app.calendar().is_open());
}

#[test]
fn c_opens_it_from_the_module_list_and_its_keys_do_not_reach_the_shell() {
    let mut app = app();

    app.handle_key(KeyCode::Char('c'));
    assert!(app.calendar().is_open());

    app.handle_key(KeyCode::Char('q'));
    assert!(!app.calendar().is_open());
    assert!(!app.should_quit, "q closed the calendar, not the program");
}

#[test]
fn the_arrows_of_the_calendar_go_to_the_next_month_and_year() {
    let mut app = app();
    open(&mut app);
    let first = app.calendar().month().unwrap();
    let arrow = |app: &App, code: KeyCode| {
        let region = app
            .hits
            .regions
            .iter()
            .find(|r| r.keys == [code] && app.hits.in_calendar(r.area.x, r.area.y))
            .unwrap_or_else(|| panic!("no arrow for {code:?}"));
        (region.area.x, region.area.y)
    };

    let (x, y) = arrow(&app, KeyCode::Right);
    app.handle_mouse(click(x, y));
    assert_eq!(
        app.calendar().month(),
        Some(first.checked_add(1.month()).unwrap())
    );

    draw(&mut app);
    let (x, y) = arrow(&app, KeyCode::Down);
    app.handle_mouse(click(x, y));
    assert_eq!(
        app.calendar().month(),
        Some(
            first
                .checked_add(1.month())
                .unwrap()
                .checked_add(1.year())
                .unwrap()
        )
    );
    assert!(
        app.calendar().is_open(),
        "a click on its arrows keeps it open"
    );
}

#[test]
fn what_is_under_the_calendar_gets_no_click_while_it_is_open() {
    let mut app = app();
    open(&mut app);
    let before = app.focus();

    // A click on the work area closes it and does not give it the focus.
    app.handle_mouse(click(40, 2));

    assert!(!app.calendar().is_open());
    assert_eq!(app.focus(), before);
}
