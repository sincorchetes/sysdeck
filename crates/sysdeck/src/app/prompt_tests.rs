//! The password prompt over the dashboard. The prompt itself is tested in `sysdeck-auth`.

use crossterm::event::KeyCode;
use sysdeck_auth::{Ask, Challenge};

use super::keys::prompt_key;
use super::*;
use crate::fake::fake;

fn challenge() -> Challenge {
    Challenge {
        action_id: "org.example.act".into(),
        message: "Authentication is needed".into(),
        user: "alice".into(),
    }
}

#[test]
fn the_app_gives_the_prompt_every_key_and_the_panels_none() {
    let (panel, log) = fake("a");
    let mut app = App::with_panels(vec![panel]);
    app.apply_ask(Ask::Begin(challenge()));

    let jobs = app.handle_key(KeyCode::Char('q'));

    assert!(jobs.is_empty());
    assert!(!app.should_quit, "a q typed in a password does not quit");
    assert!(log.borrow().keys.is_empty());
}

#[test]
fn the_app_goes_back_to_normal_once_the_request_ends() {
    let (panel, _log) = fake("a");
    let mut app = App::with_panels(vec![panel]);
    app.apply_ask(Ask::Begin(challenge()));
    app.apply_ask(Ask::End);

    app.handle_key(KeyCode::Char('q'));

    assert!(app.should_quit);
}

#[test]
fn the_app_exposes_the_prompt_the_agent_feeds() {
    let (panel, _log) = fake("a");
    let mut app = App::with_panels(vec![panel]);
    assert!(!app.prompt().is_active());

    app.apply_ask(Ask::Begin(challenge()));

    assert_eq!(app.prompt().request().unwrap().challenge, challenge());
}

#[test]
fn each_key_of_the_terminal_means_the_same_to_the_prompt() {
    for (code, key) in [
        (KeyCode::Char('a'), prompt::Key::Char('a')),
        (KeyCode::Backspace, prompt::Key::Backspace),
        (KeyCode::Enter, prompt::Key::Enter),
        (KeyCode::Esc, prompt::Key::Escape),
        (KeyCode::Tab, prompt::Key::Other),
    ] {
        assert_eq!(prompt_key(code), key);
    }
}
