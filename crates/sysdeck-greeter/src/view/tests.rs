use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::testing::{Script, password_prompt, session, wrong_password};

fn press(screen: &mut Screen<Script>, code: KeyCode) {
    screen.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn type_text(screen: &mut Screen<Script>, text: &str) {
    text.chars().for_each(|c| press(screen, KeyCode::Char(c)));
}

fn screen(replies: Vec<crate::ipc::Response>) -> Screen<Script> {
    Screen::new(Script::new(replies), vec![session("niri"), session("sway")])
}

/// What a screen of `width` by `height` shows, one string for the lot.
fn drawn(screen: &Screen<Script>, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, screen)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn each_reason_of_the_manager_has_its_own_words() {
    for (reason, words) in [
        (Reason::MustChangePassword, "password has expired"),
        (Reason::AccountExpired, "account has expired"),
        (Reason::AccountDenied, "may not log in"),
        (Reason::Unavailable, "cannot do it now"),
        (Reason::UnknownSession, "session is not available"),
    ] {
        assert!(said(reason).contains(words), "{reason:?}");
    }
}

#[test]
fn the_first_thing_asked_is_the_user() {
    let mut screen = screen(vec![]);
    type_text(&mut screen, "ana");
    let shown = drawn(&screen, 80, 20);
    assert!(shown.contains("User: ana"));
    assert!(shown.contains("Enter: continue"));
}

#[test]
fn a_secret_is_shown_as_dots_and_never_as_text() {
    let mut screen = screen(vec![password_prompt()]);
    type_text(&mut screen, "ana");
    press(&mut screen, KeyCode::Enter);
    type_text(&mut screen, "hunter2");
    let shown = drawn(&screen, 80, 20);
    assert!(shown.contains("Password: •••••••"));
    assert!(!shown.contains("hunter2"));
}

#[test]
fn the_sessions_are_listed_with_the_chosen_one_marked() {
    let mut screen = screen(vec![password_prompt()]);
    for text in ["ana", "x"] {
        type_text(&mut screen, text);
        press(&mut screen, KeyCode::Enter);
    }
    press(&mut screen, KeyCode::Down);
    let shown = drawn(&screen, 80, 20);
    assert!(shown.contains("  niri"));
    assert!(shown.contains("› sway"));
}

#[test]
fn a_rejection_is_told_in_the_box() {
    let mut screen = screen(vec![password_prompt(), wrong_password()]);
    type_text(&mut screen, "ana");
    press(&mut screen, KeyCode::Enter);
    type_text(&mut screen, "nope");
    press(&mut screen, KeyCode::Enter);
    assert!(drawn(&screen, 80, 20).contains("Wrong user or password."));
}

#[test]
fn a_lost_greetd_is_told() {
    let mut screen = Screen::new(Script::broken(), vec![]);
    type_text(&mut screen, "ana");
    press(&mut screen, KeyCode::Enter);
    assert!(drawn(&screen, 80, 20).contains("Lost the connection"));
}

#[test]
fn without_sessions_it_says_so() {
    let mut screen = Screen::new(Script::new(vec![password_prompt()]), vec![]);
    for text in ["ana", "x"] {
        type_text(&mut screen, text);
        press(&mut screen, KeyCode::Enter);
    }
    assert!(drawn(&screen, 80, 20).contains("No desktop sessions"));
}

#[test]
fn the_box_is_centered_and_a_tiny_screen_does_not_panic() {
    let area = Rect::new(0, 0, 100, 40);
    assert_eq!(centered(area, 60, 10), Rect::new(20, 15, 60, 10));
    let small = Rect::new(0, 0, 20, 4);
    assert_eq!(centered(small, 60, 10), small);
    let screen = screen(vec![]);
    drawn(&screen, 10, 3);
}
