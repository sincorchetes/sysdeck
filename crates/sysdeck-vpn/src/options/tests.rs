use super::*;

fn pairs(list: &[(&str, &str)]) -> Options {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn form() -> OptionsForm {
    OptionsForm::new(
        "forti".into(),
        pairs(&[("gateway", "vpn.example.org"), ("realm", "staff")]),
    )
}

fn press(form: &mut OptionsForm, keys: &[KeyCode]) {
    for key in keys {
        assert_eq!(form.handle_key(*key), Outcome::Open, "{key:?}");
    }
}

fn typed(form: &mut OptionsForm, text: &str) {
    for c in text.chars() {
        press(form, &[KeyCode::Char(c)]);
    }
}

#[test]
fn the_cursor_moves_and_stops_at_both_ends() {
    let mut form = form();
    press(&mut form, &[KeyCode::Char('k')]);
    assert_eq!(form.cursor, 0);
    press(
        &mut form,
        &[KeyCode::Down, KeyCode::Char('j'), KeyCode::Char('j')],
    );
    assert_eq!(form.cursor, 1);
    press(&mut form, &[KeyCode::Up]);
    assert_eq!(form.cursor, 0);
}

#[test]
fn escape_while_browsing_gives_up() {
    assert_eq!(form().handle_key(KeyCode::Esc), Outcome::Cancelled);
}

#[test]
fn a_value_is_edited_in_place_and_escape_keeps_the_old_one() {
    let mut form = form();
    press(&mut form, &[KeyCode::Enter]);
    assert_eq!(form.mode, Mode::Value("vpn.example.org".into()));
    press(&mut form, &[KeyCode::Backspace; 3]);
    typed(&mut form, "net");
    press(&mut form, &[KeyCode::Enter]);
    assert_eq!(form.options[0].1, "vpn.example.net");
    press(
        &mut form,
        &[KeyCode::Char('e'), KeyCode::Char('x'), KeyCode::Esc],
    );
    assert_eq!(form.options[0].1, "vpn.example.net");
    assert_eq!(form.mode, Mode::Browse);
}

#[test]
fn control_characters_and_long_values_are_not_taken() {
    let mut form = form();
    press(&mut form, &[KeyCode::Char('e'), KeyCode::Char('\u{1b}')]);
    assert_eq!(form.mode, Mode::Value("vpn.example.org".into()));
    let long = "v".repeat(MAX_VALUE + 10);
    typed(&mut form, &long);
    let Mode::Value(now) = &form.mode else {
        panic!("still typing")
    };
    assert_eq!(now.chars().count(), MAX_VALUE);
}

#[test]
fn a_new_option_asks_for_its_name_and_then_its_value() {
    let mut form = form();
    press(&mut form, &[KeyCode::Char('a')]);
    typed(&mut form, "trusted-cert");
    press(&mut form, &[KeyCode::Enter]);
    assert_eq!(
        form.mode,
        Mode::NewValue {
            key: "trusted-cert".into(),
            typed: String::new()
        }
    );
    typed(&mut form, "abc 123");
    press(&mut form, &[KeyCode::Enter]);
    assert_eq!(
        form.options.last().unwrap(),
        &("trusted-cert".to_owned(), "abc 123".to_owned())
    );
    assert_eq!(form.cursor, 2, "the cursor goes to the new one");
    assert_eq!(form.mode, Mode::Browse);
}

#[test]
fn a_name_takes_only_the_characters_plugins_use() {
    let mut form = form();
    press(&mut form, &[KeyCode::Char('a')]);
    typed(&mut form, "a b=c\u{e9}.d_e-f");
    assert_eq!(form.mode, Mode::NewKey("abc.d_e-f".into()));
    press(&mut form, &[KeyCode::Backspace]);
    assert_eq!(form.mode, Mode::NewKey("abc.d_e-".into()));
}

#[test]
fn an_empty_or_repeated_name_is_refused_and_stays_to_be_fixed() {
    let mut form = form();
    press(&mut form, &[KeyCode::Char('a'), KeyCode::Enter]);
    assert_eq!(form.refusal, Some(Invalid::Key));
    assert_eq!(form.mode, Mode::NewKey(String::new()));
    typed(&mut form, "realm");
    press(&mut form, &[KeyCode::Enter]);
    assert_eq!(form.refusal, Some(Invalid::Duplicate));
    assert!(matches!(form.mode, Mode::NewKey(_)));
    press(&mut form, &[KeyCode::Esc]);
    assert_eq!(form.mode, Mode::Browse);
    assert_eq!(form.options.len(), 2);
}

#[test]
fn escape_while_typing_a_new_value_adds_nothing() {
    let mut form = form();
    press(&mut form, &[KeyCode::Char('a')]);
    typed(&mut form, "x");
    press(
        &mut form,
        &[KeyCode::Enter, KeyCode::Char('1'), KeyCode::Esc],
    );
    assert_eq!(form.options.len(), 2);
}

#[test]
fn no_more_options_than_the_limit_can_be_added() {
    let many = (0..MAX_OPTIONS)
        .map(|n| (format!("k{n}"), String::new()))
        .collect();
    let mut form = OptionsForm::new("x".into(), many);
    press(&mut form, &[KeyCode::Char('a')]);
    typed(&mut form, "more");
    press(&mut form, &[KeyCode::Enter]);
    assert_eq!(form.refusal, Some(Invalid::TooMany));
    assert_eq!(form.options.len(), MAX_OPTIONS);
}

#[test]
fn d_removes_the_option_under_the_cursor_and_the_cursor_stays_in_the_list() {
    let mut form = form();
    press(&mut form, &[KeyCode::Down, KeyCode::Char('d')]);
    assert_eq!(form.options, pairs(&[("gateway", "vpn.example.org")]));
    assert_eq!(form.cursor, 0);
    press(
        &mut form,
        &[KeyCode::Char('d'), KeyCode::Char('d'), KeyCode::Enter],
    );
    assert!(form.options.is_empty());
    assert_eq!(form.mode, Mode::Browse, "nothing to edit");
}

#[test]
fn s_asks_and_only_a_yes_saves_what_is_in_the_list() {
    let mut form = form();
    press(&mut form, &[KeyCode::Char('s')]);
    assert_eq!(form.mode, Mode::Confirm);
    press(&mut form, &[KeyCode::Char('n')]);
    assert_eq!(form.mode, Mode::Browse);
    press(&mut form, &[KeyCode::Char('s')]);
    let outcome = form.handle_key(KeyCode::Char('y'));
    assert_eq!(outcome, Outcome::Apply(form.options.clone()));
}

#[test]
fn a_list_that_cannot_be_saved_says_why_and_does_not_ask() {
    let bad = pairs(&[("fine", "x"), ("bad key", "y")]);
    let mut form = OptionsForm::new("x".into(), bad);
    press(&mut form, &[KeyCode::Char('s')]);
    assert_eq!(form.refusal, Some(Invalid::Key));
    assert_eq!(form.mode, Mode::Browse);
    press(&mut form, &[KeyCode::Char('j')]);
    assert_eq!(form.refusal, None, "the next key clears it");
}
