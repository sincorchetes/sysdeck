use super::*;

fn prompt() -> Prompt {
    Prompt::new("cafe".into(), "/i".into(), "/ap".into(), Security::Wpa2)
}

fn type_in(prompt: &mut Prompt, text: &str) {
    for c in text.chars() {
        assert_eq!(prompt.handle_key(KeyCode::Char(c)), Outcome::Open);
    }
}

#[test]
fn typing_grows_the_password_and_backspace_shortens_it() {
    let mut prompt = prompt();
    type_in(&mut prompt, "abc");
    assert_eq!(prompt.typed_len(), 3);
    prompt.handle_key(KeyCode::Backspace);
    assert_eq!(prompt.typed_len(), 2);
    prompt.handle_key(KeyCode::Backspace);
    prompt.handle_key(KeyCode::Backspace);
    prompt.handle_key(KeyCode::Backspace);
    assert_eq!(prompt.typed_len(), 0);
}

#[test]
fn only_printable_ascii_is_taken_and_only_up_to_the_longest_passphrase() {
    let mut prompt = prompt();
    for key in [KeyCode::Char('\u{f1}'), KeyCode::Char('\n'), KeyCode::Tab] {
        prompt.handle_key(key);
    }
    assert_eq!(prompt.typed_len(), 0);
    type_in(&mut prompt, " ");
    assert_eq!(prompt.typed_len(), 1, "a space is part of a passphrase");
    type_in(&mut prompt, &"a".repeat(MAX_PASSPHRASE + 5));
    assert_eq!(prompt.typed_len(), MAX_PASSPHRASE);
}

#[test]
fn enter_with_a_good_password_submits_the_join_and_forgets_what_was_typed() {
    let mut prompt = prompt();
    type_in(&mut prompt, "12345678");
    let Outcome::Submit(command) = prompt.handle_key(KeyCode::Enter) else {
        panic!("expected a submission");
    };
    assert_eq!(
        command,
        Command::Join {
            interface: "/i".into(),
            access_point: "/ap".into(),
            security: Security::Wpa2,
            password: Secret::for_security(Security::Wpa2, "12345678"),
            keep: false,
        }
    );
    assert_eq!(prompt.typed_len(), 0);
}

#[test]
fn enter_with_a_password_wpa_would_refuse_keeps_the_question_open_and_says_so() {
    let mut prompt = prompt();
    type_in(&mut prompt, "short");
    assert_eq!(prompt.handle_key(KeyCode::Enter), Outcome::Open);
    assert!(prompt.refused);
    assert_eq!(prompt.typed_len(), 5, "what was typed can be fixed");
}

#[test]
fn the_refusal_goes_away_with_the_next_edit() {
    for key in [KeyCode::Char('x'), KeyCode::Backspace] {
        let mut prompt = prompt();
        prompt.handle_key(KeyCode::Enter);
        assert!(prompt.refused);
        prompt.handle_key(key);
        assert!(!prompt.refused);
    }
}

#[test]
fn escape_gives_up_and_other_keys_do_nothing() {
    let mut prompt = prompt();
    assert_eq!(prompt.handle_key(KeyCode::Up), Outcome::Open);
    assert_eq!(prompt.handle_key(KeyCode::Esc), Outcome::Cancelled);
}
