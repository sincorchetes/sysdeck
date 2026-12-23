use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, Update};

use super::*;
use crate::fake::{SharedLog, fake};

/// An app with three fake panels `a`, `b` and `c`, and their logs.
fn three() -> (App, [SharedLog; 3]) {
    let ((a, la), (b, lb), (c, lc)) = (fake("a"), fake("b"), fake("c"));
    (App::with_panels(vec![a, b, c]), [la, lb, lc])
}

fn selected_id(app: &App) -> &'static str {
    app.panels()[app.selected()].id()
}

fn press(app: &mut App, codes: &[KeyCode]) {
    for code in codes {
        app.handle_key(*code);
    }
}

// --- navigation ---

#[test]
fn starts_on_the_first_panel_with_the_sidebar_focused() {
    let (app, _) = three();
    assert_eq!(selected_id(&app), "a");
    assert_eq!(app.focus(), Focus::Sidebar);
    assert!(!app.should_quit);
}

#[test]
fn next_advances_and_wraps() {
    let (mut app, _) = three();
    app.next();
    assert_eq!(selected_id(&app), "b");
    app.next();
    app.next();
    assert_eq!(selected_id(&app), "a");
}

#[test]
fn prev_wraps_to_the_last() {
    let (mut app, _) = three();
    app.prev();
    assert_eq!(selected_id(&app), "c");
    app.prev();
    assert_eq!(selected_id(&app), "b");
}

#[test]
fn down_keys_select_the_next_panel() {
    for code in [KeyCode::Down, KeyCode::Char('j')] {
        let (mut app, _) = three();
        app.handle_key(code);
        assert_eq!(selected_id(&app), "b", "{code:?}");
    }
}

#[test]
fn up_keys_select_the_previous_panel() {
    for code in [KeyCode::Up, KeyCode::Char('k')] {
        let (mut app, _) = three();
        app.handle_key(code);
        assert_eq!(selected_id(&app), "c", "{code:?}");
    }
}

#[test]
fn q_quits_from_anywhere_and_esc_quits_from_the_sidebar() {
    for (focus_keys, quit_key) in [
        (vec![], KeyCode::Char('q')),
        (vec![], KeyCode::Esc),
        (vec![KeyCode::Enter], KeyCode::Char('q')),
    ] {
        let (mut app, _) = three();
        press(&mut app, &focus_keys);
        app.handle_key(quit_key);
        assert!(app.should_quit, "{quit_key:?} after {focus_keys:?}");
    }
}

#[test]
fn quit_sets_the_flag() {
    let (mut app, _) = three();
    app.quit();
    assert!(app.should_quit);
}

// --- focus ---

#[test]
fn open_keys_move_the_focus_to_the_work_area() {
    for code in [KeyCode::Enter, KeyCode::Right, KeyCode::Char('l')] {
        let (mut app, _) = three();
        app.handle_key(code);
        assert_eq!(app.focus(), Focus::Work, "{code:?}");
    }
}

#[test]
fn back_keys_return_to_the_sidebar_and_esc_does_not_quit_from_the_work_area() {
    for code in [KeyCode::Esc, KeyCode::Left, KeyCode::Char('h')] {
        let (mut app, _) = three();
        app.handle_key(KeyCode::Enter);
        app.handle_key(code);
        assert_eq!(app.focus(), Focus::Sidebar, "{code:?}");
        assert!(!app.should_quit, "{code:?}");
    }
}

#[test]
fn the_shell_keys_are_not_passed_to_the_panel() {
    let (mut app, [la, ..]) = three();
    press(
        &mut app,
        &[KeyCode::Down, KeyCode::Up, KeyCode::Enter, KeyCode::Esc],
    );
    assert!(la.borrow().keys.is_empty(), "{:?}", la.borrow().keys);
}

// --- keys for the panel ---

#[test]
fn other_keys_go_to_the_selected_panel_with_the_current_focus() {
    let (mut app, [la, lb, lc]) = three();
    app.handle_key(KeyCode::Down); // b
    assert_eq!(app.handle_key(KeyCode::Char('r')).len(), 1);
    app.handle_key(KeyCode::Enter);
    app.handle_key(KeyCode::Tab);

    assert_eq!(
        lb.borrow().keys,
        [
            (KeyCode::Char('r'), Focus::Sidebar),
            (KeyCode::Tab, Focus::Work)
        ]
    );
    assert!(la.borrow().keys.is_empty() && lc.borrow().keys.is_empty());
}

#[test]
fn in_the_work_area_the_arrows_scroll_instead_of_changing_panel() {
    let (mut app, [_, lb, _]) = three();
    app.handle_key(KeyCode::Down); // b
    app.handle_key(KeyCode::Enter);
    press(&mut app, &[KeyCode::Down, KeyCode::Char('j'), KeyCode::Up]);
    assert_eq!(selected_id(&app), "b");
    assert_eq!(lb.borrow().keys.len(), 3);
}

#[test]
fn a_panel_taking_text_gets_every_key_while_it_has_the_focus() {
    let (mut app, [la, _, _]) = three();
    app.handle_key(KeyCode::Enter);
    la.borrow_mut().capturing = true;
    press(
        &mut app,
        &[KeyCode::Char('q'), KeyCode::Char('h'), KeyCode::Esc],
    );
    assert!(!app.should_quit);
    assert_eq!(app.focus(), Focus::Work);
    assert_eq!(
        la.borrow().keys,
        [
            (KeyCode::Char('q'), Focus::Work),
            (KeyCode::Char('h'), Focus::Work),
            (KeyCode::Esc, Focus::Work)
        ]
    );
}

#[test]
fn once_the_panel_stops_taking_text_the_shell_keys_work_again() {
    let (mut app, [la, _, _]) = three();
    app.handle_key(KeyCode::Enter);
    la.borrow_mut().capturing = true;
    app.handle_key(KeyCode::Char('x'));
    la.borrow_mut().capturing = false;
    app.handle_key(KeyCode::Char('h'));
    assert_eq!(app.focus(), Focus::Sidebar);
    assert_eq!(la.borrow().keys.len(), 1);
}

#[test]
fn from_the_sidebar_a_panel_taking_text_does_not_get_the_shell_keys() {
    let (mut app, [la, _, _]) = three();
    la.borrow_mut().capturing = true;
    app.handle_key(KeyCode::Char('q'));
    assert!(app.should_quit);
    assert!(la.borrow().keys.is_empty());
}

mod config;
mod lifecycle;
