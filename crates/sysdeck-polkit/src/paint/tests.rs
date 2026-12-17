use sysdeck_auth::prompt::{Key, Prompt};
use sysdeck_auth::{Ask, Challenge};
use tokio::sync::oneshot;

use super::*;

// The language is global: these tests read English, the one nothing else changes.
fn asking(echo: bool, typed: &str, message: &str) -> Prompt {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(Challenge {
        action_id: "org.example.act".into(),
        message: message.into(),
        user: "alice".into(),
    }));
    let (reply, _answer) = oneshot::channel();
    prompt.apply(Ask::Prompt {
        text: "Password: ".into(),
        echo,
        reply,
    });
    for c in typed.chars() {
        prompt.handle_key(Key::Char(c));
    }
    prompt
}

fn texts(prompt: &Prompt) -> Vec<String> {
    let lines = words(prompt.request().unwrap());
    lines.into_iter().map(|(text, _)| text).collect()
}

#[test]
fn it_says_what_is_wanted_and_by_whom_without_showing_the_password() {
    let said = texts(&asking(false, "secret", "Needed to do it"));
    assert_eq!(
        said,
        [
            "Authentication required",
            "Needed to do it",
            "Authenticating as alice",
            "",
            "Password: ••••••▏",
            "",
            "Enter: accept · Esc: cancel",
        ]
    );
}

#[test]
fn what_may_be_seen_is_and_a_long_password_has_no_telling_length() {
    assert!(texts(&asking(true, "bob", "m")).contains(&"Password: bob▏".to_owned()));
    let long = texts(&asking(false, &"x".repeat(100), "m"));
    let line = format!("Password: {}▏", "•".repeat(MARKS));
    assert!(long.contains(&line));
}

#[test]
fn with_no_message_the_action_is_named_and_what_is_outside_is_cleaned() {
    assert_eq!(texts(&asking(false, "", ""))[1], "org.example.act");
    let cleaned = texts(&asking(
        false,
        "",
        &format!("a\u{1b}\nb{}", "c".repeat(999)),
    ));
    assert!(cleaned[1].starts_with("abc"));
    assert_eq!(cleaned[1].chars().count(), LONGEST);
}

#[test]
fn trouble_is_told_in_its_color() {
    let mut prompt = asking(false, "", "m");
    prompt.apply(Ask::Failed { attempts_left: 2 });
    prompt.apply(Ask::Notice {
        text: "caps lock".into(),
        error: false,
    });
    prompt.apply(Ask::Notice {
        text: "locked".into(),
        error: true,
    });
    let lines = words(prompt.request().unwrap());
    let role = |text: &str| lines.iter().find(|(t, _)| t == text).map(|(_, r)| *r);
    assert_eq!(role("caps lock"), Some(Role::Quiet));
    assert_eq!(role("locked"), Some(Role::Wrong));
    assert_eq!(role("Wrong password. Attempts left: 2"), Some(Role::Wrong));
}

#[test]
fn waiting_is_said_when_nothing_is_asked() {
    let mut prompt = Prompt::default();
    prompt.apply(Ask::Begin(Challenge {
        action_id: "a".into(),
        message: "m".into(),
        user: "u".into(),
    }));
    assert!(texts(&prompt).contains(&"Waiting for the system…".to_owned()));
}
