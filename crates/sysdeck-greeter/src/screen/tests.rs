use sysdeck_pam::MAX_SECRET;

use super::*;
use crate::testing::{Script, password_prompt, session, wrong_password};

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn type_text(screen: &mut Screen<Script>, text: &str) {
    for c in text.chars() {
        screen.key(press(KeyCode::Char(c)));
    }
}

fn screen(replies: Vec<crate::ipc::Response>) -> Screen<Script> {
    Screen::new(Script::new(replies), vec![session("niri"), session("sway")])
}

/// A screen that is past the password, asking for the session.
fn ready() -> Screen<Script> {
    let mut screen = screen(vec![password_prompt()]);
    type_text(&mut screen, "ana");
    screen.key(press(KeyCode::Enter));
    type_text(&mut screen, "hunter2");
    screen.key(press(KeyCode::Enter));
    screen
}

#[test]
fn a_user_a_password_and_a_session_end_the_greeter() {
    let mut screen = ready();
    assert_eq!(*screen.login().step(), Step::Ready);
    screen.key(press(KeyCode::Enter));
    assert!(screen.is_done());
}

#[test]
fn what_is_typed_is_cleared_once_sent() {
    let mut screen = screen(vec![password_prompt()]);
    type_text(&mut screen, "ana");
    assert_eq!(screen.typed(), "ana");
    screen.key(press(KeyCode::Enter));
    assert_eq!(screen.typed(), "");
    type_text(&mut screen, "hunter2");
    screen.key(press(KeyCode::Enter));
    assert_eq!(screen.typed(), "");
}

#[test]
fn backspace_and_control_u_erase() {
    let mut screen = screen(vec![]);
    type_text(&mut screen, "anna");
    screen.key(press(KeyCode::Backspace));
    assert_eq!(screen.typed(), "ann");
    screen.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    assert_eq!(screen.typed(), "");
}

#[test]
fn control_combinations_and_control_characters_are_not_text() {
    let mut screen = screen(vec![]);
    screen.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    screen.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT));
    screen.key(press(KeyCode::Char('\u{1b}')));
    assert_eq!(screen.typed(), "");
}

#[test]
fn a_line_has_a_limit_and_erasing_takes_back_what_was_over_it_first() {
    let mut screen = screen(vec![]);
    type_text(&mut screen, &"a".repeat(MAX_SECRET - 1));
    // Two bytes do not fit in the one left, and nothing after them is taken.
    type_text(&mut screen, "\u{e9}b");
    assert_eq!(screen.typed().len(), MAX_SECRET - 1);

    screen.key(press(KeyCode::Backspace));
    screen.key(press(KeyCode::Backspace));
    assert_eq!(screen.typed().len(), MAX_SECRET - 1);
    screen.key(press(KeyCode::Backspace));
    assert_eq!(screen.typed().len(), MAX_SECRET - 2);
}

#[test]
fn erasing_takes_a_whole_character() {
    let mut screen = screen(vec![]);
    type_text(&mut screen, "jos\u{e9}");

    screen.key(press(KeyCode::Backspace));

    assert_eq!(screen.typed(), "jos");
}

#[test]
fn an_answer_longer_than_pam_takes_is_refused_and_not_sent_cut() {
    // A second reply would be taken by an answer that was sent.
    let mut screen = screen(vec![password_prompt()]);
    type_text(&mut screen, "ana");
    screen.key(press(KeyCode::Enter));
    type_text(&mut screen, &"p".repeat(MAX_SECRET + 1));

    screen.key(press(KeyCode::Enter));

    assert_eq!(*screen.login().step(), Step::User);
    assert_eq!(screen.login().notes(), [crate::login::Note::Rejected]);
    assert_eq!(screen.typed(), "");
}

#[test]
fn nothing_is_typed_when_a_session_is_being_chosen() {
    let mut screen = ready();
    type_text(&mut screen, "abc");
    assert_eq!(screen.typed(), "");
}

#[test]
fn the_choice_of_session_goes_round_in_both_directions() {
    let mut screen = ready();
    assert_eq!(screen.selected(), 0);
    screen.key(press(KeyCode::Down));
    assert_eq!(screen.selected(), 1);
    screen.key(press(KeyCode::Tab));
    assert_eq!(screen.selected(), 0);
    screen.key(press(KeyCode::Up));
    assert_eq!(screen.selected(), 1);
    screen.key(press(KeyCode::BackTab));
    assert_eq!(screen.selected(), 0);
}

#[test]
fn the_arrows_do_nothing_before_the_session_is_asked() {
    let mut screen = screen(vec![]);
    screen.key(press(KeyCode::Down));
    assert_eq!(screen.selected(), 0);
}

#[test]
fn without_sessions_there_is_nothing_to_start() {
    let mut screen = Screen::new(Script::new(vec![password_prompt()]), vec![]);
    type_text(&mut screen, "ana");
    screen.key(press(KeyCode::Enter));
    screen.key(press(KeyCode::Enter));
    screen.key(press(KeyCode::Down));
    screen.key(press(KeyCode::Up));
    screen.key(press(KeyCode::Enter));
    assert_eq!(*screen.login().step(), Step::Ready);
    assert!(!screen.is_done());
}

#[test]
fn escape_starts_over_from_the_user() {
    let mut screen = screen(vec![password_prompt()]);
    type_text(&mut screen, "ana");
    screen.key(press(KeyCode::Enter));
    type_text(&mut screen, "half a pass");
    screen.key(press(KeyCode::Esc));
    assert_eq!(*screen.login().step(), Step::User);
    assert_eq!(screen.typed(), "");
}

#[test]
fn a_wrong_password_goes_back_to_the_user_with_a_note() {
    let mut screen = screen(vec![password_prompt(), wrong_password()]);
    type_text(&mut screen, "ana");
    screen.key(press(KeyCode::Enter));
    type_text(&mut screen, "nope");
    screen.key(press(KeyCode::Enter));
    assert_eq!(*screen.login().step(), Step::User);
    assert_eq!(screen.login().notes(), [crate::login::Note::Rejected]);
}

#[test]
fn a_greetd_that_fails_starts_over_and_says_so_until_the_next_key() {
    let mut screen = Screen::new(Script::broken(), vec![session("niri")]);
    type_text(&mut screen, "ana");
    screen.key(press(KeyCode::Enter));
    assert!(screen.lost());
    assert_eq!(*screen.login().step(), Step::User);
    assert_eq!(screen.typed(), "");
    screen.key(press(KeyCode::Char('a')));
    assert!(!screen.lost());
}
