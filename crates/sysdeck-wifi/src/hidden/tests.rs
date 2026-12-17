use super::*;

fn form() -> HiddenForm {
    HiddenForm::new("/i".into())
}

fn type_in(form: &mut HiddenForm, text: &str) {
    for c in text.chars() {
        assert_eq!(form.handle_key(KeyCode::Char(c)), Outcome::Open);
    }
}

fn filled() -> HiddenForm {
    let mut form = form();
    type_in(&mut form, "secret-net");
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Tab);
    type_in(&mut form, "hunter2hunter2");
    form
}

#[test]
fn the_name_is_typed_first_and_bounded_in_bytes() {
    let mut form = form();
    type_in(&mut form, &"a".repeat(MAX_SSID + 5));
    assert_eq!(form.name.len(), MAX_SSID);
    form.handle_key(KeyCode::Backspace);
    assert_eq!(form.name.len(), MAX_SSID - 1);
    form.handle_key(KeyCode::Char('\u{1b}'));
    assert_eq!(
        form.name.len(),
        MAX_SSID - 1,
        "control characters are not taken"
    );
}

#[test]
fn a_name_with_wide_characters_never_passes_the_limit() {
    let mut form = form();
    type_in(&mut form, &"\u{e9}".repeat(MAX_SSID));
    assert!(form.name.len() <= MAX_SSID);
}

#[test]
fn tab_walks_the_fields_in_a_ring_and_back_tab_walks_it_the_other_way() {
    let mut form = form();
    let seen: Vec<Field> = (0..4)
        .map(|_| {
            form.handle_key(KeyCode::Tab);
            form.focus
        })
        .collect();
    assert_eq!(
        seen,
        [
            Field::Security,
            Field::Password,
            Field::Name,
            Field::Security
        ]
    );
    form.handle_key(KeyCode::BackTab);
    form.handle_key(KeyCode::BackTab);
    assert_eq!(form.focus, Field::Password);
}

#[test]
fn the_security_is_chosen_with_the_arrows_or_space_and_an_open_one_has_no_password() {
    let mut form = form();
    form.handle_key(KeyCode::Tab);
    assert_eq!(form.security, Security::Wpa2);
    for expected in [Security::Wpa3, Security::Wep, Security::Owe] {
        form.handle_key(KeyCode::Right);
        assert_eq!(form.security, expected);
    }
    form.handle_key(KeyCode::Char(' '));
    assert_eq!(form.security, Security::Open);
    assert_eq!(form.fields(), [Field::Name, Field::Security]);
    form.handle_key(KeyCode::Left);
    assert_eq!(form.security, Security::Owe);
    assert_eq!(form.fields().len(), 2, "OWE has no password either");
    form.handle_key(KeyCode::Left);
    assert_eq!(form.fields().len(), 3, "WEP has a key");
}

#[test]
fn the_arrows_do_nothing_outside_the_security_row() {
    let mut form = form();
    form.handle_key(KeyCode::Right);
    assert_eq!(form.security, Security::Wpa2);
}

#[test]
fn enter_with_a_name_and_a_good_password_joins_and_forgets_what_was_typed() {
    let mut form = filled();
    let outcome = form.handle_key(KeyCode::Enter);
    let Outcome::Submit(Command::JoinHidden {
        interface,
        name,
        security,
        password,
        keep,
    }) = outcome
    else {
        panic!("expected a join");
    };
    assert_eq!((interface.as_str(), name.as_str()), ("/i", "secret-net"));
    assert_eq!(security, Security::Wpa2);
    assert_eq!(password.unwrap().expose(), "hunter2hunter2");
    assert!(!keep, "the panel decides, not the form");
    assert_eq!(form.typed_len(), 0);
}

#[test]
fn an_open_network_joins_without_a_password() {
    let mut form = form();
    type_in(&mut form, "cafe");
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Right);
    let outcome = form.handle_key(KeyCode::Enter);
    assert!(matches!(
        outcome,
        Outcome::Submit(Command::JoinHidden {
            security: Security::Open,
            password: None,
            ..
        })
    ));
}

#[test]
fn no_name_is_refused_and_the_cursor_goes_to_it() {
    let mut form = form();
    form.handle_key(KeyCode::Tab);
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(form.refusal, Some(Refusal::BadName));
    assert_eq!(form.focus, Field::Name);
}

#[test]
fn a_password_wpa_would_not_accept_is_refused_and_the_cursor_goes_to_it() {
    let mut form = form();
    type_in(&mut form, "cafe");
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Tab);
    type_in(&mut form, "short");
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(form.refusal, Some(Refusal::BadPassword));
    assert_eq!(form.focus, Field::Password);
    form.handle_key(KeyCode::Char('x'));
    assert_eq!(form.refusal, None, "typing clears the complaint");
}

#[test]
fn escape_gives_up() {
    assert_eq!(form().handle_key(KeyCode::Esc), Outcome::Cancelled);
}

#[test]
fn the_password_is_printable_ascii_only() {
    let mut form = form();
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Char('\u{f1}'));
    assert_eq!(form.typed_len(), 0);
    type_in(&mut form, &"a".repeat(MAX_PASSPHRASE + 3));
    assert_eq!(form.typed_len(), MAX_PASSPHRASE);
}

#[test]
fn a_wep_network_takes_a_wep_key_and_not_a_wpa_passphrase() {
    let mut form = form();
    type_in(&mut form, "old");
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Right);
    form.handle_key(KeyCode::Tab);
    type_in(&mut form, "12345678");
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(form.refusal, Some(Refusal::BadPassword));
    for _ in 0..3 {
        form.handle_key(KeyCode::Backspace);
    }
    let Outcome::Submit(Command::JoinHidden {
        security, password, ..
    }) = form.handle_key(KeyCode::Enter)
    else {
        panic!("a five character key is a WEP key");
    };
    assert_eq!(security, Security::Wep);
    assert_eq!(password.unwrap().expose(), "12345");
}

#[test]
fn an_owe_network_joins_without_a_password() {
    let mut form = form();
    type_in(&mut form, "enhanced");
    form.handle_key(KeyCode::Tab);
    for _ in 0..3 {
        form.handle_key(KeyCode::Right);
    }
    assert!(matches!(
        form.handle_key(KeyCode::Enter),
        Outcome::Submit(Command::JoinHidden {
            security: Security::Owe,
            password: None,
            ..
        })
    ));
}
