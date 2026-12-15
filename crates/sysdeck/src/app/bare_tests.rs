use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sysdeck_panel::{Focus, Update};

use super::App;
use crate::fake::{SharedLog, fake};

fn app() -> (App, SharedLog) {
    let (wifi, _) = fake("wifi");
    let (terminal, log) = fake("terminal");
    log.borrow_mut().capturing = true;
    log.borrow_mut().takes_paste = true;
    (App::with_panels(vec![wifi, terminal]), log)
}

fn press(app: &mut App, c: char) {
    app.handle_key_event(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
}

/// A key press after which the panel asks to show or hide the module list.
fn toggle(app: &mut App, log: &SharedLog) {
    log.borrow_mut().sidebar_toggle = true;
    press(app, 'm');
}

fn program_ended(app: &mut App, log: &SharedLog) {
    log.borrow_mut().release = true;
    app.apply(Update {
        panel: "terminal",
        message: Box::new(()),
    });
}

#[test]
fn it_starts_on_the_terminal_alone() {
    let (mut app, _) = app();
    app.start_as_terminal();
    assert_eq!((app.selected(), app.focus()), (1, Focus::Work));
    assert!(app.is_bare());
}

#[test]
fn the_panel_brings_the_list_back_and_hides_it_again() {
    let (mut app, log) = app();
    app.start_as_terminal();
    toggle(&mut app, &log);
    assert_eq!((app.focus(), app.is_bare()), (Focus::Sidebar, false));
    press(&mut app, 'l');
    assert!(!app.is_bare(), "it stays until asked to hide");
    toggle(&mut app, &log);
    assert!(app.is_bare());
}

fn chord(app: &mut App, then: char) {
    app.handle_key_event(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL));
    press(app, then);
}

#[test]
fn the_same_keys_hide_the_list_from_the_list_itself() {
    let (mut app, log) = app();
    app.start_as_terminal();
    toggle(&mut app, &log);
    chord(&mut app, 'm');
    assert_eq!((app.focus(), app.is_bare()), (Focus::Work, true));
    assert!(!app.is_folded(), "Ctrl+B is not the key that folds");
}

#[test]
fn from_another_module_they_open_the_terminal() {
    let (mut app, log) = app();
    chord(&mut app, 'm');
    assert_eq!((app.selected(), app.is_bare()), (1, true));
    assert_eq!(log.borrow().opened, 1);
}

#[test]
fn another_key_after_the_leader_does_nothing() {
    let (mut app, _) = app();
    chord(&mut app, 'q');
    assert!(!app.should_quit);
    press(&mut app, 'm');
    assert!(!app.is_bare(), "the leader does not linger");
}

#[test]
fn the_list_shows_whenever_the_terminal_is_not_in_use() {
    let (mut app, _) = app();
    app.start_as_terminal();
    app.focus = Focus::Sidebar;
    assert!(!app.is_bare());
    app.selected = 0;
    app.focus = Focus::Work;
    assert!(!app.is_bare());
}

#[test]
fn as_a_terminal_it_closes_when_its_last_program_ends() {
    let (mut app, log) = app();
    app.start_as_terminal();
    program_ended(&mut app, &log);
    assert!(app.should_quit);
}

#[test]
fn as_the_dashboard_it_only_gives_the_focus_back() {
    let (mut app, log) = app();
    app.selected = 1;
    app.focus = Focus::Work;
    program_ended(&mut app, &log);
    assert_eq!((app.should_quit, app.focus()), (false, Focus::Sidebar));
}

#[test]
fn without_the_terminal_it_starts_as_usual() {
    let (wifi, _) = fake("wifi");
    let mut app = App::with_panels(vec![wifi]);
    app.start_as_terminal();
    assert_eq!((app.focus(), app.is_bare()), (Focus::Sidebar, false));
}

#[test]
fn pasted_text_goes_only_to_a_panel_in_use_that_takes_it() {
    let (mut app, log) = app();
    app.paste("lost");
    assert!(!app.wants_paste());
    app.start_as_terminal();
    assert!(app.wants_paste());
    app.paste("kept");
    assert_eq!(log.borrow().pasted, ["kept"]);
}

fn launcher() -> (App, SharedLog) {
    let (apps, log) = fake("apps");
    let (terminal, _) = fake("terminal");
    let mut app = App::with_panels(vec![apps, terminal]);
    app.start_as_launcher();
    (app, log)
}

fn launched(app: &mut App, log: &SharedLog) {
    log.borrow_mut().launched = true;
    app.apply(Update {
        panel: "apps",
        message: Box::new(()),
    });
}

#[test]
fn the_launcher_starts_on_the_apps_alone_drawn_compact() {
    let (app, log) = launcher();

    assert_eq!((app.selected(), app.focus()), (0, Focus::Work));
    assert!(app.is_bare());
    assert!(log.borrow().compact);
}

#[test]
fn the_session_menu_starts_alone_on_its_own_panel_and_not_on_the_apps() {
    let (apps, apps_log) = fake("apps");
    let (session, session_log) = fake("session");
    let mut app = App::with_panels(vec![apps, session]);

    app.start_as_session_menu();

    assert_eq!((app.selected(), app.focus()), (1, Focus::Work));
    assert!(app.is_bare());
    assert!(session_log.borrow().compact);
    assert!(!apps_log.borrow().compact);
}

#[test]
fn the_session_menu_closes_with_esc_and_when_something_is_done() {
    let (session, log) = fake("session");
    let mut app = App::with_panels(vec![session]);
    app.start_as_session_menu();
    app.handle_key(KeyCode::Esc);
    assert!(app.should_quit);

    let (session, log_again) = fake("session");
    let mut app = App::with_panels(vec![session]);
    app.start_as_session_menu();
    log_again.borrow_mut().launched = true;
    app.apply(Update {
        panel: "session",
        message: Box::new(()),
    });
    assert!(app.should_quit);
    drop(log);
}

#[test]
fn asking_for_the_session_menu_without_its_panel_starts_as_usual() {
    let (apps, _) = fake("apps");
    let mut app = App::with_panels(vec![apps]);
    assert!(app.start_as_session_menu().is_empty());
    assert!(!app.is_bare());
}

#[test]
fn a_launcher_that_asks_to_give_the_focus_back_closes_instead_of_showing_the_list() {
    let (mut app, log) = launcher();
    log.borrow_mut().capturing = true;
    log.borrow_mut().release = true;

    app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    assert!(app.should_quit);
}

#[test]
fn a_panel_that_asks_for_the_focus_back_outside_a_launcher_goes_to_the_list() {
    let (apps, log) = fake("apps");
    let mut app = App::with_panels(vec![apps]);
    app.handle_key(KeyCode::Enter);
    log.borrow_mut().capturing = true;
    log.borrow_mut().release = true;

    app.handle_key_event(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    assert!(!app.should_quit);
    assert_eq!(app.focus(), Focus::Sidebar);
}

#[test]
fn the_launcher_closes_when_an_application_is_started() {
    let (mut app, log) = launcher();

    launched(&mut app, &log);

    assert!(app.should_quit);
}

#[test]
fn the_launcher_closes_with_esc_and_not_to_a_module_list() {
    let (mut app, _) = launcher();

    app.handle_key(KeyCode::Esc);

    assert!(app.should_quit);
}

#[test]
fn an_application_started_from_the_ordinary_dashboard_does_not_close_it() {
    let (apps, log) = fake("apps");
    let mut app = App::with_panels(vec![apps]);
    app.handle_key(KeyCode::Enter);

    launched(&mut app, &log);

    assert!(!app.should_quit);
}

#[test]
fn a_panel_asked_for_by_name_starts_alone_on_the_whole_screen_and_not_compact() {
    let (apps, apps_log) = fake("apps");
    let (wifi, log) = fake("wifi");
    let mut app = App::with_panels(vec![apps, wifi]);
    app.start_as_panel("wifi");
    assert_eq!((app.selected(), app.focus()), (1, Focus::Work));
    assert!(app.is_bare());
    assert!(!log.borrow().compact, "it is not the launcher");
    assert!(!apps_log.borrow().compact);
}

#[test]
fn a_panel_asked_for_by_name_closes_with_esc() {
    let (wifi, _) = fake("wifi");
    let mut app = App::with_panels(vec![wifi]);
    app.start_as_panel("wifi");
    app.handle_key(KeyCode::Esc);
    assert!(app.should_quit);
}

#[test]
fn a_panel_this_build_does_not_have_starts_as_usual() {
    let (apps, _) = fake("apps");
    let mut app = App::with_panels(vec![apps]);
    assert!(app.start_as_panel("wifi").is_empty());
    assert!(!app.is_bare());
    assert!(app.start_as_panel("").is_empty());
}
