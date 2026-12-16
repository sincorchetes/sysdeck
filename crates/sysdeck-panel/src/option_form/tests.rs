use super::*;

fn digits(c: char) -> bool {
    c.is_ascii_digit()
}

fn form() -> OptionForm {
    OptionForm::new(
        "x",
        vec![
            OptionRow::toggle("on", true),
            OptionRow::choice("mode", vec!["a".into(), "b".into(), "c".into()], 0),
            OptionRow::text("number", "7", digits, 4, "none"),
        ],
    )
}

fn press(form: &mut OptionForm, keys: &[KeyCode]) {
    for key in keys {
        assert_eq!(form.handle_key(*key), OptionOutcome::Open, "{key:?}");
    }
}

#[test]
fn the_rows_start_with_what_they_were_given() {
    let form = form();
    assert!(form.toggled(0));
    assert_eq!((form.chosen(1), form.typed(2)), (0, "7"));
    assert!(!form.toggled(1) && form.chosen(0) == 0 && form.typed(0).is_empty());
    assert!(!form.toggled(99));
}

#[test]
fn space_and_the_arrows_flip_and_cycle_where_the_cursor_is() {
    let mut form = form();
    press(&mut form, &[KeyCode::Char(' ')]);
    assert!(!form.toggled(0));
    press(&mut form, &[KeyCode::Tab, KeyCode::Right, KeyCode::Right]);
    assert_eq!(form.chosen(1), 2);
    press(&mut form, &[KeyCode::Char(' ')]);
    assert_eq!(form.chosen(1), 0, "it goes around");
    press(&mut form, &[KeyCode::Left]);
    assert_eq!(form.chosen(1), 2);
}

#[test]
fn text_takes_only_the_characters_allowed_up_to_its_limit() {
    let mut form = form();
    press(&mut form, &[KeyCode::BackTab]);
    assert_eq!(form.focus, 2);
    for c in "a1b2c3d4".chars() {
        press(&mut form, &[KeyCode::Char(c)]);
    }
    assert_eq!(form.typed(2), "7123");
    press(&mut form, &[KeyCode::Backspace, KeyCode::Backspace]);
    assert_eq!(form.typed(2), "71");
    press(&mut form, &[KeyCode::Right, KeyCode::Char(' ')]);
    assert_eq!(
        form.typed(2),
        "71",
        "no choice to make, and a space is not a digit"
    );
}

#[test]
fn the_cursor_goes_around_the_rows() {
    let mut form = form();
    press(&mut form, &[KeyCode::Up]);
    assert_eq!(form.focus, 2);
    press(&mut form, &[KeyCode::Down]);
    assert_eq!(form.focus, 0);
}

#[test]
fn enter_asks_the_panel_to_review_and_escape_gives_up() {
    assert_eq!(form().handle_key(KeyCode::Enter), OptionOutcome::Review);
    assert_eq!(form().handle_key(KeyCode::Esc), OptionOutcome::Cancelled);
}

#[test]
fn a_refusal_moves_the_cursor_and_the_next_key_clears_it() {
    let mut form = form();
    form.refuse(2, "no good");
    assert_eq!((form.focus, form.refusal.as_deref()), (2, Some("no good")));
    press(&mut form, &[KeyCode::Char('1')]);
    assert_eq!(form.refusal, None);
    form.refuse(99, "off the end");
    assert_eq!(form.focus, 2, "the last row at most");
}

#[test]
fn only_a_yes_to_the_question_applies_and_any_other_key_goes_back() {
    let mut form = form();
    form.ask("sure?");
    assert_eq!(form.handle_key(KeyCode::Char('n')), OptionOutcome::Open);
    assert!(form.question.is_none());
    form.ask("sure?");
    assert_eq!(form.handle_key(KeyCode::Char('y')), OptionOutcome::Apply);
    form.ask("sure?");
    assert_eq!(
        form.handle_key(KeyCode::Esc),
        OptionOutcome::Open,
        "not a give up while asked"
    );
}

#[test]
fn a_secret_takes_anything_printable_up_to_its_limit_and_keeps_it_apart_from_the_screen() {
    let mut form = OptionForm::new("x", vec![OptionRow::secret("PIN", 6, "unchanged")]);
    for c in "p\u{e9}ss\u{1b}word".chars() {
        press(&mut form, &[KeyCode::Char(c)]);
    }
    assert_eq!(
        form.typed(0),
        "p\u{e9}ssword"[..6].to_owned(),
        "bounded in bytes, no control characters"
    );
}

#[test]
fn a_form_can_say_its_own_keys_in_the_line_below() {
    let plain = form();
    assert!(plain.hint.is_none());
    let said = form().with_hint("Enter: send it");
    assert_eq!(said.hint.as_deref(), Some("Enter: send it"));
}

#[test]
fn a_text_can_be_put_in_a_row_that_takes_it_and_in_no_other() {
    let mut form = form();
    assert!(form.set_text(2, "1234"));
    assert_eq!(form.typed(2), "1234");
    assert!(!form.set_text(2, "12345"), "longer than the row takes");
    assert!(
        !form.set_text(2, "12a"),
        "a character the row does not take"
    );
    assert_eq!(form.typed(2), "1234", "a refused text changes nothing");
    assert!(!form.set_text(0, "x") && !form.set_text(1, "x") && !form.set_text(9, "x"));
    assert!(form.toggled(0) && form.chosen(1) == 0);
}

#[test]
fn a_row_that_is_only_shown_can_be_changed() {
    let mut form = OptionForm::new("x", vec![OptionRow::fixed("key", "old")]);
    assert!(form.set_text(0, "new"));
    assert!(matches!(&form.rows[0].setting, Setting::Fixed(shown) if shown == "new"));
}
