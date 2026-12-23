use std::path::PathBuf;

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

#[test]
fn a_path_takes_the_user_to_the_panel_that_shows_files() {
    let (finder, asked) = fake("finder");
    let (files, got) = fake("files");
    got.borrow_mut().files = true;
    let mut app = App::with_panels(vec![finder, files]);
    press(&mut app, KeyCode::Enter);
    asked.borrow_mut().reveal = Some("/home/a/b.txt".into());
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(got.borrow().revealed, [PathBuf::from("/home/a/b.txt")]);
    assert_eq!(
        (app.selected(), app.focus(), got.borrow().opened),
        (1, Focus::Work, 1)
    );
    assert_eq!(asked.borrow().reveal, None, "asked once");
}

#[test]
fn with_no_files_panel_the_user_stays_where_they_are() {
    let (finder, asked) = fake("finder");
    let mut app = App::with_panels(vec![finder]);
    press(&mut app, KeyCode::Enter);
    asked.borrow_mut().reveal = Some("/home/a/b.txt".into());
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(app.selected(), 0);
}

fn a_console() -> sysdeck_panel::Attach {
    sysdeck_panel::Attach {
        title: "console: vm0".into(),
        input: Box::new(std::io::sink()),
        output: Box::new(std::io::empty()),
    }
}

#[test]
fn a_stream_that_a_job_brought_takes_the_user_to_the_terminal_without_a_key() {
    let (machines, asked) = fake("machines");
    let (terminal, term) = fake("terminal");
    term.borrow_mut().terminal = true;
    let mut app = App::with_panels(vec![machines, terminal]);
    press(&mut app, KeyCode::Enter);
    asked.borrow_mut().stream = Some(a_console());
    let jobs = app.apply(sysdeck_panel::Update {
        panel: "machines",
        message: Box::new(()),
    });
    assert!(
        jobs.len() <= 1,
        "the jobs of the terminal come back to be started"
    );
    assert_eq!(term.borrow().streams, ["console: vm0"]);
    assert_eq!((app.selected(), app.focus()), (1, Focus::Work));
    assert!(asked.borrow().stream.is_none(), "taken once");
}

#[test]
fn a_stream_nobody_can_show_is_dropped_and_the_user_stays() {
    let (machines, asked) = fake("machines");
    let mut app = App::with_panels(vec![machines]);
    press(&mut app, KeyCode::Enter);
    asked.borrow_mut().stream = Some(a_console());
    let jobs = app.apply(sysdeck_panel::Update {
        panel: "machines",
        message: Box::new(()),
    });
    assert!(jobs.is_empty());
    assert_eq!(app.selected(), 0);
    assert!(
        asked.borrow().stream.is_none(),
        "it does not linger to fire on a later message"
    );
}

#[test]
fn a_stream_asked_for_with_a_key_gets_there_too() {
    let (machines, asked) = fake("machines");
    let (terminal, term) = fake("terminal");
    term.borrow_mut().terminal = true;
    let mut app = App::with_panels(vec![machines, terminal]);
    press(&mut app, KeyCode::Enter);
    asked.borrow_mut().stream = Some(a_console());
    press(&mut app, KeyCode::Char('o'));
    assert_eq!(term.borrow().streams, ["console: vm0"]);
    assert_eq!(app.selected(), 1);
}
