//! The help modal in the shell: how `?` opens it, what it takes while it is open, and
//! what it lists.

use std::borrow::Cow;

use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, Placeholder};

use super::*;
use crate::fake::{SharedLog, fake};

fn three() -> (App, [SharedLog; 3]) {
    let ((a, la), (b, lb), (c, lc)) = (fake("a"), fake("b"), fake("c"));
    (App::with_panels(vec![a, b, c]), [la, lb, lc])
}

fn press(app: &mut App, codes: &[KeyCode]) {
    for code in codes {
        app.handle_key(*code);
    }
}

fn is_open(app: &mut App) -> bool {
    app.help_modal_mut().is_open()
}

#[test]
fn a_question_mark_opens_it_from_the_list_of_modules_without_bothering_the_panel() {
    let (mut app, [a, ..]) = three();

    app.handle_key(KeyCode::Char('?'));

    assert!(is_open(&mut app));
    assert!(a.borrow().keys.is_empty(), "the panel never heard of it");
    assert_eq!(app.focus(), Focus::Sidebar);
}

#[test]
fn a_question_mark_opens_it_from_the_work_area_too() {
    let (mut app, [a, ..]) = three();
    press(&mut app, &[KeyCode::Enter]);

    app.handle_key(KeyCode::Char('?'));

    assert!(is_open(&mut app));
    assert!(a.borrow().keys.is_empty());
    assert_eq!(app.focus(), Focus::Work);
}

#[test]
fn another_question_mark_closes_it() {
    let (mut app, _) = three();

    press(&mut app, &[KeyCode::Char('?'), KeyCode::Char('?')]);

    assert!(!is_open(&mut app));
}

#[test]
fn escape_closes_it_and_leaves_the_focus_where_it_was() {
    let (mut app, _) = three();
    press(
        &mut app,
        &[KeyCode::Enter, KeyCode::Char('?'), KeyCode::Esc],
    );

    assert!(!is_open(&mut app));
    assert_eq!(
        app.focus(),
        Focus::Work,
        "Esc closed the modal, not the work area"
    );
}

#[test]
fn q_closes_it_and_does_not_quit() {
    let (mut app, _) = three();

    press(&mut app, &[KeyCode::Char('?'), KeyCode::Char('q')]);

    assert!(!is_open(&mut app));
    assert!(!app.should_quit);
    app.handle_key(KeyCode::Char('q'));
    assert!(app.should_quit, "the next q is the shell's again");
}

#[test]
fn what_is_pressed_while_it_is_open_reaches_nothing_under_it() {
    let (mut app, [a, b, _]) = three();
    press(&mut app, &[KeyCode::Char('?')]);

    press(
        &mut app,
        &[
            KeyCode::Down,
            KeyCode::Char('j'),
            KeyCode::Enter,
            KeyCode::Char('x'),
        ],
    );

    assert_eq!(app.selected(), 0, "the sidebar did not move");
    assert_eq!(app.focus(), Focus::Sidebar);
    assert!(a.borrow().keys.is_empty() && b.borrow().keys.is_empty());
    assert!(is_open(&mut app));
}

#[test]
fn the_scrolling_keys_scroll_it() {
    let (mut app, _) = three();
    press(&mut app, &[KeyCode::Char('?'), KeyCode::PageDown]);

    assert_eq!(app.help_modal_mut().scroll_mut().offset(), 10);
}

#[test]
fn it_opens_at_the_top_each_time() {
    let (mut app, _) = three();
    press(
        &mut app,
        &[KeyCode::Char('?'), KeyCode::PageDown, KeyCode::Esc],
    );

    app.handle_key(KeyCode::Char('?'));

    assert_eq!(app.help_modal_mut().scroll_mut().offset(), 0);
}

#[test]
fn a_panel_that_is_taking_text_gets_the_question_mark_as_text() {
    let (mut app, [a, ..]) = three();
    press(&mut app, &[KeyCode::Enter]);
    a.borrow_mut().capturing = true;

    app.handle_key(KeyCode::Char('?'));

    assert!(!is_open(&mut app), "it is a character of the filter");
    assert_eq!(
        a.borrow().keys.last(),
        Some(&(KeyCode::Char('?'), Focus::Work))
    );
}

#[test]
fn a_panel_that_captures_text_does_not_get_in_the_way_from_the_module_list() {
    let (mut app, [a, ..]) = three();
    a.borrow_mut().capturing = true;

    app.handle_key(KeyCode::Char('?'));

    assert!(
        is_open(&mut app),
        "the focus is not on the work area, so nothing is being typed"
    );
}

#[test]
fn it_lists_the_keys_of_the_selected_panel_and_then_those_of_the_shell() {
    let (mut app, _) = three();
    app.handle_key(KeyCode::Down); // b

    let (title, groups) = app.help_content();

    assert_eq!(title, "b");
    let titles: Vec<&str> = groups.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles, ["keys of b", "Everywhere"]);
    assert_eq!(groups[0].shortcuts[0].what, "does x in b");
}

#[test]
fn a_panel_with_no_shortcuts_is_told_so_instead_of_leaving_a_hole() {
    fn title() -> Cow<'static, str> {
        Cow::Borrowed("Wifi")
    }
    let mut app = App::with_panels(vec![Box::new(Placeholder::new("wifi", title, "*"))]);

    let (title, groups) = app.help_content();

    assert_eq!(title, "Wifi");
    assert_eq!(groups[0].title, "Wifi");
    assert_eq!(
        groups[0].shortcuts[0].what,
        "This module has no shortcuts yet."
    );
    assert_eq!(groups.last().unwrap().title, "Everywhere");
    app.handle_key(KeyCode::Char('?'));
    assert!(is_open(&mut app));
}

#[test]
fn without_panels_it_still_lists_the_shells_keys() {
    let mut app = App::with_panels(vec![]);

    app.handle_key(KeyCode::Char('?'));
    let (title, groups) = app.help_content();

    assert!(is_open(&mut app));
    assert_eq!(title, "");
    assert_eq!(groups.last().unwrap().title, "Everywhere");
}
