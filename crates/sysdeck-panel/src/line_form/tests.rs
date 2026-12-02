use super::*;

fn type_in(form: &mut LineForm, text: &str) {
    for c in text.chars() {
        assert_eq!(form.handle_key(KeyCode::Char(c)), LineOutcome::Open);
    }
}

#[test]
fn typing_grows_the_line_and_backspace_shortens_it() {
    let mut form = LineForm::new("t", "q");
    type_in(&mut form, "/tmp/a b");
    assert_eq!(form.text, "/tmp/a b");
    form.handle_key(KeyCode::Backspace);
    assert_eq!(form.text, "/tmp/a ");
}

#[test]
fn enter_sends_what_was_typed_without_the_spaces_around_it() {
    let mut form = LineForm::new("t", "q");
    type_in(&mut form, "  ~/work.conf ");
    assert_eq!(
        form.handle_key(KeyCode::Enter),
        LineOutcome::Submit("~/work.conf".into())
    );
}

#[test]
fn enter_with_nothing_typed_sends_nothing() {
    let mut form = LineForm::new("t", "q");
    assert_eq!(form.handle_key(KeyCode::Enter), LineOutcome::Open);
    type_in(&mut form, "   ");
    assert_eq!(form.handle_key(KeyCode::Enter), LineOutcome::Open);
}

#[test]
fn control_characters_and_other_keys_are_not_taken() {
    let mut form = LineForm::new("t", "q");
    for code in [
        KeyCode::Char('\n'),
        KeyCode::Char('\x1b'),
        KeyCode::F(1),
        KeyCode::Tab,
        KeyCode::Left,
    ] {
        assert_eq!(form.handle_key(code), LineOutcome::Open);
    }
    assert_eq!(form.text, "");
    type_in(&mut form, "caf\u{e9}");
    assert_eq!(form.text, "caf\u{e9}");
}

#[test]
fn the_line_is_cut_at_the_longest_and_a_letter_that_does_not_fit_is_not_cut_in_half() {
    let mut form = LineForm::new("t", "q");
    type_in(&mut form, &"x".repeat(MAX_LINE + 10));
    assert_eq!(form.text.len(), MAX_LINE);
    form.handle_key(KeyCode::Backspace);
    type_in(&mut form, "\u{e9}");
    assert_eq!(form.text.len(), MAX_LINE - 1, "two bytes do not fit in one");
}

#[test]
fn escape_gives_up() {
    assert_eq!(
        LineForm::new("t", "q").handle_key(KeyCode::Esc),
        LineOutcome::Cancelled
    );
}

#[test]
fn a_prefilled_form_starts_with_the_text_to_edit() {
    let mut form = LineForm::new("t", "q").prefilled("old.txt");
    form.handle_key(KeyCode::Backspace);
    type_in(&mut form, "g");
    assert_eq!(
        form.handle_key(KeyCode::Enter),
        LineOutcome::Submit("old.tx".to_owned() + "g")
    );
}
