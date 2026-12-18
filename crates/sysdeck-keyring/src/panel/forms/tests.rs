use std::collections::BTreeMap;

use super::*;

fn type_in(form: &mut Form, text: &str) {
    for c in text.chars() {
        form.handle_key(KeyCode::Char(c));
    }
}

fn next(form: &mut Form) {
    form.handle_key(KeyCode::Tab);
}

fn item(kind: &str) -> Item {
    let mut attributes = BTreeMap::new();
    attributes.insert("user".to_owned(), "ana".to_owned());
    attributes.insert("url".to_owned(), "https://bank".to_owned());
    attributes.insert("uuid".to_owned(), "keep-me".to_owned());
    Item {
        id: "0".repeat(32),
        kind: kind.to_owned(),
        name: "bank".into(),
        attributes,
    }
}

#[test]
fn a_password_is_asked_twice_and_both_have_to_be_the_same() {
    let mut form = Form::create();
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, "empty");
    type_in(&mut form, "correct horse");
    next(&mut form);
    type_in(&mut form, "correct hors");
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, "different");
    type_in(&mut form, "e");
    assert_eq!(
        form.handle_key(KeyCode::Enter),
        Outcome::Send(Command::Create {
            password: Secret::new("correct horse"),
            login: true
        })
    );
}

#[test]
fn a_new_password_for_an_open_vault_is_sent_as_a_new_password() {
    let mut form = Form::password();
    type_in(&mut form, "another one");
    next(&mut form);
    type_in(&mut form, "another one");
    assert_eq!(
        form.handle_key(KeyCode::Enter),
        Outcome::Send(Command::SetPassword(Secret::new("another one")))
    );
}

#[test]
fn how_strong_a_new_password_is_shows_under_it_and_only_tells() {
    let mut form = Form::create();
    type_in(&mut form, "password");
    assert!(drawn(&form).contains("weak"), "{}", drawn(&form));
    for _ in 0..8 {
        form.handle_key(KeyCode::Backspace);
    }
    type_in(&mut form, "k9#Vq2!xLp7@mZ4w");
    let shown = drawn(&form);
    assert!(
        shown.contains("strong") && !shown.contains("k9#Vq2"),
        "{shown}"
    );
    // A weak password is still taken: the user decides.
    for _ in 0..16 {
        form.handle_key(KeyCode::Backspace);
    }
    type_in(&mut form, "password");
    next(&mut form);
    type_in(&mut form, "password");
    assert!(matches!(form.handle_key(KeyCode::Enter), Outcome::Send(_)));
}

#[test]
fn a_new_entry_shows_the_strength_of_a_password_and_not_of_other_secrets() {
    let mut form = Form::add();
    for _ in 0..4 {
        next(&mut form);
    }
    type_in(&mut form, "password");
    assert!(drawn(&form).contains("weak"), "{}", drawn(&form));
    let mut other = Form::add();
    other.handle_key(KeyCode::Right);
    for _ in 0..4 {
        next(&mut other);
    }
    type_in(&mut other, "password");
    assert!(!drawn(&other).contains("weak"), "{}", drawn(&other));
}

fn drawn(form: &Form) -> String {
    use ratatui::{Terminal, backend::TestBackend};
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
    terminal.draw(|f| form.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..30)
        .flat_map(|y| (0..120).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect()
}

#[test]
fn unlocking_sends_the_password_and_cancelling_sends_nothing() {
    let mut form = Form::unlock();
    type_in(&mut form, "correct horse");
    assert_eq!(
        form.handle_key(KeyCode::Enter),
        Outcome::Send(Command::Unlock(Secret::new("correct horse")))
    );
    assert_eq!(Form::unlock().handle_key(KeyCode::Esc), Outcome::Cancelled);
}

#[test]
fn a_new_entry_needs_a_name_and_a_secret() {
    let mut form = Form::add();
    next(&mut form);
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, "no name");
    type_in(&mut form, "bank");
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, "no secret");
}

#[test]
fn a_new_entry_is_sent_with_what_was_typed() {
    let mut form = Form::add();
    next(&mut form);
    type_in(&mut form, "bank");
    next(&mut form);
    type_in(&mut form, "ana");
    next(&mut form);
    type_in(&mut form, "https://bank");
    next(&mut form);
    type_in(&mut form, "s3cret");
    next(&mut form);
    type_in(&mut form, "a note");
    let Outcome::Send(Command::Add { kind, fields }) = form.handle_key(KeyCode::Enter) else {
        panic!("it is complete");
    };
    assert_eq!(kind, "password");
    assert_eq!(fields.name, "bank");
    assert_eq!(fields.attributes["user"], "ana");
    assert_eq!(fields.attributes["url"], "https://bank");
    assert_eq!(fields.secret, Some(Secret::new("s3cret")));
    assert_eq!(fields.notes, Some(Secret::new("a note")));
}

#[test]
fn the_kind_is_chosen_and_a_one_time_code_is_one_of_them() {
    let mut form = Form::add();
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Right);
    next(&mut form);
    type_in(&mut form, "mail");
    for _ in 0..3 {
        next(&mut form);
    }
    type_in(&mut form, "GEZDGNBVGY3TQOJQ");
    let Outcome::Send(Command::Add { kind, .. }) = form.handle_key(KeyCode::Enter) else {
        panic!("it is complete");
    };
    assert_eq!(kind, "totp");
}

#[test]
fn an_empty_user_or_address_leaves_no_attribute() {
    let mut form = Form::add();
    next(&mut form);
    type_in(&mut form, "bank");
    for _ in 0..3 {
        next(&mut form);
    }
    type_in(&mut form, "x");
    let Outcome::Send(Command::Add { fields, .. }) = form.handle_key(KeyCode::Enter) else {
        panic!("it is complete");
    };
    assert!(fields.attributes.is_empty());
}

#[test]
fn editing_starts_from_the_entry_and_empty_secret_and_notes_are_kept() {
    let mut form = Form::edit(item("password"));
    let Outcome::Send(Command::Change { id, fields }) = form.handle_key(KeyCode::Enter) else {
        panic!("it can be sent as it is");
    };
    assert_eq!(id, "0".repeat(32));
    assert_eq!(fields.name, "bank");
    assert_eq!((fields.secret, fields.notes), (None, None));
    assert_eq!(fields.attributes["user"], "ana");
    assert_eq!(fields.attributes["uuid"], "keep-me");
}

#[test]
fn editing_changes_what_is_typed_and_removes_what_is_emptied() {
    let mut form = Form::edit(item("password"));
    for _ in 0..40 {
        form.handle_key(KeyCode::Backspace);
    }
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, "no name");
    type_in(&mut form, "bank 2");
    next(&mut form);
    for _ in 0..40 {
        form.handle_key(KeyCode::Backspace);
    }
    next(&mut form);
    next(&mut form);
    type_in(&mut form, "new secret");
    let Outcome::Send(Command::Change { fields, .. }) = form.handle_key(KeyCode::Enter) else {
        panic!("it is complete");
    };
    assert_eq!(fields.name, "bank 2");
    assert!(!fields.attributes.contains_key("user"));
    assert_eq!(fields.attributes["url"], "https://bank");
    assert_eq!(fields.attributes["uuid"], "keep-me");
    assert_eq!(fields.secret, Some(Secret::new("new secret")));
}

#[test]
fn a_control_character_cannot_be_typed_in_a_name() {
    let mut form = Form::add();
    next(&mut form);
    form.handle_key(KeyCode::Char('\u{7}'));
    form.handle_key(KeyCode::Char('a'));
    form.handle_key(KeyCode::Char('\u{1b}'));
    for _ in 0..2 {
        next(&mut form);
    }
    next(&mut form);
    type_in(&mut form, "x");
    let Outcome::Send(Command::Add { fields, .. }) = form.handle_key(KeyCode::Enter) else {
        panic!("it is complete");
    };
    assert_eq!(fields.name, "a");
}

#[test]
fn editing_shows_the_strength_of_a_password_and_not_of_other_kinds() {
    let strong_word = |kind: &str| {
        let mut form = Form::edit(item(kind));
        for _ in 0..3 {
            next(&mut form);
        }
        type_in(&mut form, "password");
        drawn(&form).contains("weak")
    };
    assert!(strong_word("password"));
    assert!(!strong_word("secret"));
}

#[test]
fn a_new_keyring_opens_with_the_login_password_unless_the_user_chooses_its_own() {
    let mut own = Form::create();
    type_in(&mut own, "correct horse");
    next(&mut own);
    type_in(&mut own, "correct horse");
    next(&mut own);
    next(&mut own);
    own.handle_key(KeyCode::Right);
    assert_eq!(
        own.handle_key(KeyCode::Enter),
        Outcome::Send(Command::Create {
            password: Secret::new("correct horse"),
            login: false
        })
    );
}

#[test]
fn the_password_of_the_login_is_taken_as_typed() {
    let mut form = Form::login_slot();
    type_in(&mut form, "the login");
    assert_eq!(
        form.handle_key(KeyCode::Enter),
        Outcome::Send(Command::SetLoginSlot(Secret::new("the login")))
    );
    assert_eq!(
        Form::login_slot().handle_key(KeyCode::Esc),
        Outcome::Cancelled
    );
}
