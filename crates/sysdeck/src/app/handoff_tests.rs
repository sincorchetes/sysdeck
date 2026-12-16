use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use sysdeck_panel::Focus;

use super::*;
use crate::fake::fake;

fn press(app: &mut App, code: KeyCode) {
    let _ = app.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE));
}

#[test]
fn a_command_takes_the_user_to_the_terminal() {
    let (asker, asked) = fake("packages");
    let (terminal, term) = fake("terminal");
    term.borrow_mut().terminal = true;
    let mut app = App::with_panels(vec![asker, terminal]);
    press(&mut app, KeyCode::Enter);
    asked.borrow_mut().command = Some("sudo pacman -Syu".into());
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(term.borrow().typed, ["sudo pacman -Syu"]);
    assert_eq!((app.selected(), app.focus()), (1, Focus::Work));
}

#[test]
fn with_no_terminal_the_user_stays_where_they_are() {
    let (asker, asked) = fake("packages");
    let mut app = App::with_panels(vec![asker]);
    press(&mut app, KeyCode::Enter);
    asked.borrow_mut().command = Some("sudo pacman -Syu".into());
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(app.selected(), 0);
}

#[test]
fn a_package_file_takes_the_user_to_who_installs_it() {
    let (files, asked) = fake("files");
    let (packages, got) = fake("packages");
    got.borrow_mut().installer = true;
    let mut app = App::with_panels(vec![files, packages]);
    press(&mut app, KeyCode::Enter);
    asked.borrow_mut().package = Some("/home/a/x.deb".into());
    press(&mut app, KeyCode::Char('i'));
    assert_eq!(got.borrow().opened_files, ["/home/a/x.deb"]);
    assert_eq!((app.selected(), got.borrow().opened), (1, 1));
}

#[test]
fn a_unit_takes_the_user_to_the_panel_that_shows_the_journal() {
    let (apps, asked) = fake("apps");
    let (logs, got) = fake("logs");
    got.borrow_mut().journal = true;
    let mut app = App::with_panels(vec![apps, logs]);
    press(&mut app, KeyCode::Enter);
    asked.borrow_mut().log_unit = Some("app-sysdeck-x-1.service".into());
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(got.borrow().shown_logs, ["app-sysdeck-x-1.service"]);
    assert_eq!(
        (app.selected(), app.focus(), got.borrow().opened),
        (1, Focus::Work, 1)
    );
    assert_eq!(asked.borrow().log_unit, None, "asked once");
}

#[test]
fn with_no_journal_panel_the_user_stays_where_they_are() {
    let (apps, asked) = fake("apps");
    let mut app = App::with_panels(vec![apps]);
    press(&mut app, KeyCode::Enter);
    asked.borrow_mut().log_unit = Some("app-sysdeck-x-1.service".into());
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.selected(), 0);
}
