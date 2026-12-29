use sysdeck_core::keyring::prompt::Kind;
use sysdeck_overlay::{Content, Key, Role};
use tokio::sync::oneshot;

use crate::ask::{Asking, Question};

// The language is global: these tests read English, the one nothing else changes.
fn asking(kind: Kind, left: Option<u32>) -> Asking {
    changed_asking(kind, left, false)
}

fn changed_asking(kind: Kind, left: Option<u32>, changed: bool) -> Asking {
    let (reply, _answer) = oneshot::channel();
    let mut asking = Asking::default();
    asking.event(Question {
        kind,
        attempts_left: left,
        login_changed: changed,
        wants: None,
        reply,
    });
    asking
}

fn texts(asking: &Asking) -> Vec<String> {
    asking
        .lines()
        .unwrap()
        .into_iter()
        .map(|(text, _)| text)
        .collect()
}

fn type_in(asking: &mut Asking, text: &str) {
    for c in text.chars() {
        asking.key(Key::Char(c));
    }
}

#[test]
fn unlocking_says_what_is_wanted_and_hides_the_password() {
    let mut asking = asking(Kind::Unlock, None);
    type_in(&mut asking, "secret");
    assert_eq!(
        texts(&asking),
        [
            "Keyring",
            "The keyring is locked",
            "",
            "Password: ••••••▏",
            "",
            "Enter: unlock · Esc: cancel",
        ]
    );
}

#[test]
fn a_long_password_has_no_telling_length() {
    let mut asking = asking(Kind::Unlock, None);
    type_in(&mut asking, &"x".repeat(100));
    let line = format!("Password: {}▏", "•".repeat(32));
    assert!(texts(&asking).contains(&line));
}

#[test]
fn a_wrong_password_says_how_many_tries_are_left_in_the_color_of_trouble() {
    let asking = asking(Kind::Unlock, Some(3));
    let lines = asking.lines().unwrap();
    let wrong = lines
        .iter()
        .find(|(text, _)| text == "Wrong password. Attempts left: 3");
    assert_eq!(wrong.map(|(_, role)| *role), Some(Role::Wrong));
}

#[test]
fn a_new_keyring_says_how_strong_the_password_is_and_that_nothing_recovers_it() {
    let mut asking = asking(Kind::Create, None);
    type_in(&mut asking, "password");
    let said = texts(&asking);
    assert_eq!(said[0], "New keyring");
    assert!(said.iter().any(|line| line.contains("weak")), "{said:?}");
    assert!(said.contains(&"Nothing can recover this password.".to_owned()));
    asking.key(Key::Enter);
    let said = texts(&asking);
    assert!(said.contains(&"Again: ▏".to_owned()), "{said:?}");
    assert!(
        !said.iter().any(|line| line.contains("weak")),
        "the strength is told once"
    );
}

#[test]
fn two_that_differ_are_told_so() {
    let mut asking = asking(Kind::Create, None);
    type_in(&mut asking, "one");
    asking.key(Key::Enter);
    type_in(&mut asking, "two");
    asking.key(Key::Enter);
    assert!(texts(&asking).contains(&"The two passwords are not the same.".to_owned()));
}

#[test]
fn a_changed_login_password_says_so_when_unlocking_and_only_then() {
    let said = texts(&changed_asking(Kind::Unlock, None, true));
    assert!(
        said.contains(
            &"The password of your login changed. Type the previous one; the new one is asked next, or set in the Keyring panel."
                .to_owned()
        )
    );
    let creating = texts(&changed_asking(Kind::Create, None, true));
    assert!(!creating.iter().any(|line| line.contains("login changed")));
    assert!(
        !texts(&asking(Kind::Unlock, None))
            .iter()
            .any(|line| line.contains("login changed"))
    );
}

#[test]
fn the_new_password_of_the_login_is_asked_once_with_words_of_its_own() {
    let mut asking = asking(Kind::Login, None);
    type_in(&mut asking, "new");
    assert_eq!(
        texts(&asking),
        [
            "Keyring",
            "To open the keyring with your login from now on, type the new password of your login.",
            "",
            "Password: •••▏",
            "",
            "Enter: accept · Esc: not now",
        ]
    );
    asking.key(Key::Enter);
    assert!(
        asking.lines().is_none(),
        "one Enter answers it, with no second asking"
    );
}
