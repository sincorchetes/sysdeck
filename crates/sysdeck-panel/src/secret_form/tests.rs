use super::*;

fn form(keys: &[&str]) -> SecretForm {
    SecretForm::new("work", None, keys.iter().map(|k| (*k).to_owned()).collect())
}

fn type_in(form: &mut SecretForm, text: &str) {
    for c in text.chars() {
        assert_eq!(form.handle_key(KeyCode::Char(c)), SecretOutcome::Open);
    }
}

#[test]
fn typing_grows_the_secret_and_backspace_shortens_it_and_only_the_length_is_known() {
    let mut form = form(&["password"]);
    type_in(&mut form, "abc");
    assert_eq!(form.typed(0), 3);
    form.handle_key(KeyCode::Backspace);
    assert_eq!(form.typed(0), 2);
    assert_eq!(form.typed(9), 0, "there is no such secret");
}

#[test]
fn control_characters_are_not_taken_and_other_keys_do_nothing() {
    let mut form = form(&["password"]);
    for code in [
        KeyCode::Char('\n'),
        KeyCode::Char('\x1b'),
        KeyCode::F(1),
        KeyCode::Left,
    ] {
        assert_eq!(form.handle_key(code), SecretOutcome::Open);
    }
    assert_eq!(form.typed(0), 0);
    type_in(&mut form, "contraseña ✓");
    assert_eq!(form.typed(0), 12, "passwords are not only ASCII");
}

#[test]
fn a_secret_is_cut_at_the_longest_one() {
    let mut form = form(&["password"]);
    type_in(&mut form, &"x".repeat(MAX_SECRET + 10));
    assert_eq!(form.typed(0), MAX_SECRET);
    form.handle_key(KeyCode::Backspace);
    type_in(&mut form, "\u{1f512}");
    assert_eq!(
        form.typed(0),
        MAX_SECRET - 1,
        "a letter that does not fit is not cut in half"
    );
}

#[test]
fn enter_goes_to_the_next_secret_and_on_the_last_sends_them_all_in_order() {
    let mut form = form(&["password", "cert-pass"]);
    type_in(&mut form, "one");
    assert_eq!(form.handle_key(KeyCode::Enter), SecretOutcome::Open);
    assert_eq!(form.focus, 1);
    type_in(&mut form, "two");
    let outcome = form.handle_key(KeyCode::Enter);
    assert_eq!(
        outcome,
        SecretOutcome::Submit(vec!["one".into(), "two".into()])
    );
    assert_eq!(
        form.typed(0),
        0,
        "what was typed is not kept once it is sent"
    );
}

#[test]
fn a_secret_left_empty_is_not_sent_and_the_next_edit_clears_the_reminder() {
    let mut form = form(&["password", "cert-pass"]);
    type_in(&mut form, "one");
    form.handle_key(KeyCode::Enter);
    assert_eq!(form.handle_key(KeyCode::Enter), SecretOutcome::Open);
    assert!(form.missing);
    form.handle_key(KeyCode::Char('x'));
    assert!(!form.missing);
}

#[test]
fn a_form_with_nothing_to_ask_sends_nothing() {
    let mut form = form(&[]);
    assert_eq!(form.handle_key(KeyCode::Enter), SecretOutcome::Open);
    assert!(form.missing);
}

#[test]
fn tab_and_the_arrows_move_between_secrets_and_stop_at_the_ends() {
    let mut form = form(&["a", "b", "c"]);
    form.handle_key(KeyCode::Up);
    assert_eq!(form.focus, 0);
    for _ in 0..5 {
        form.handle_key(KeyCode::Tab);
    }
    assert_eq!(form.focus, 2);
    form.handle_key(KeyCode::BackTab);
    form.handle_key(KeyCode::Down);
    assert_eq!(form.focus, 2);
}

#[test]
fn escape_gives_up() {
    assert_eq!(
        form(&["password"]).handle_key(KeyCode::Esc),
        SecretOutcome::Cancelled
    );
}

#[test]
fn the_secrets_are_in_no_debug_of_the_outcome_and_how_many_there_are_is() {
    let submitted = SecretOutcome::Submit(vec!["hunter2".to_owned(), "swordfish".to_owned()]);
    let shown = format!("{submitted:?}");
    assert!(
        !shown.contains("hunter2") && !shown.contains("swordfish"),
        "{shown}"
    );
    assert_eq!(shown, "Submit([hidden; 2])");
    assert_eq!(format!("{:?}", SecretOutcome::Open), "Open");
    assert_eq!(format!("{:?}", SecretOutcome::Cancelled), "Cancelled");
}
