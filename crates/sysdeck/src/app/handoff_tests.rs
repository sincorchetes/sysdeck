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
