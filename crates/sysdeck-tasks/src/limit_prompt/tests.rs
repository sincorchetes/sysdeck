use sysdeck_core::limit::LimitKind;

use super::*;

fn prompt() -> LimitPrompt {
    LimitPrompt::new(
        UnitTarget {
            name: "nginx.service".into(),
            user: false,
        },
        Limits::default(),
    )
}

fn type_in(prompt: &mut LimitPrompt, text: &str) {
    for c in text.chars() {
        assert_eq!(prompt.handle_key(KeyCode::Char(c)), LimitKey::Nothing);
    }
}

#[test]
fn it_starts_empty_and_waiting_for_text() {
    let prompt = prompt();
    assert_eq!(prompt.text, "");
    assert_eq!(prompt.step, LimitStep::Typing(None));
}

#[test]
fn typed_characters_make_the_line_and_backspace_takes_one_back() {
    let mut prompt = prompt();

    type_in(&mut prompt, "mem 2G");
    prompt.handle_key(KeyCode::Backspace);

    assert_eq!(prompt.text, "mem 2");
}

#[test]
fn a_valid_line_asks_to_confirm_it() {
    let mut prompt = prompt();
    type_in(&mut prompt, "mem 2G");

    assert_eq!(prompt.handle_key(KeyCode::Enter), LimitKey::Nothing);

    let limit = Limit::new(LimitKind::MemoryMax, Some(2 << 30)).unwrap();
    assert_eq!(prompt.step, LimitStep::Confirming(limit));
}

#[test]
fn a_line_that_cannot_be_read_says_why_and_stays_to_be_fixed() {
    let mut prompt = prompt();
    type_in(&mut prompt, "mem lots");

    prompt.handle_key(KeyCode::Enter);

    assert!(matches!(
        prompt.step,
        LimitStep::Typing(Some(LimitError::BadValue(_)))
    ));
    assert_eq!(prompt.text, "mem lots", "what was typed is kept");
}

#[test]
fn editing_clears_the_complaint() {
    let mut prompt = prompt();
    type_in(&mut prompt, "x");
    prompt.handle_key(KeyCode::Enter);
    assert!(matches!(prompt.step, LimitStep::Typing(Some(_))));

    prompt.handle_key(KeyCode::Backspace);

    assert_eq!(prompt.step, LimitStep::Typing(None));
}

#[test]
fn an_empty_line_is_a_complaint_not_a_limit() {
    let mut prompt = prompt();

    prompt.handle_key(KeyCode::Enter);

    assert_eq!(prompt.step, LimitStep::Typing(Some(LimitError::Empty)));
}

#[test]
fn yes_or_enter_applies_what_was_confirmed() {
    for yes in [KeyCode::Char('y'), KeyCode::Enter] {
        let mut prompt = prompt();
        type_in(&mut prompt, "cpu 200");
        prompt.handle_key(KeyCode::Enter);

        let key = prompt.handle_key(yes);

        let limit = Limit::new(LimitKind::CpuWeight, Some(200)).unwrap();
        assert_eq!(key, LimitKey::Apply(limit), "{yes:?}");
    }
}

#[test]
fn no_or_escape_goes_back_to_the_line_with_its_text() {
    for no in [KeyCode::Char('n'), KeyCode::Esc] {
        let mut prompt = prompt();
        type_in(&mut prompt, "cpu 200");
        prompt.handle_key(KeyCode::Enter);

        assert_eq!(prompt.handle_key(no), LimitKey::Nothing, "{no:?}");

        assert_eq!(prompt.step, LimitStep::Typing(None));
        assert_eq!(prompt.text, "cpu 200");
    }
}

#[test]
fn any_other_key_while_confirming_changes_nothing() {
    let mut prompt = prompt();
    type_in(&mut prompt, "cpu 200");
    prompt.handle_key(KeyCode::Enter);
    let before = prompt.clone();

    for code in [KeyCode::Char('x'), KeyCode::Down, KeyCode::Tab] {
        assert_eq!(prompt.handle_key(code), LimitKey::Nothing);
    }

    assert_eq!(prompt, before);
}

#[test]
fn escape_while_typing_closes_the_prompt() {
    let mut prompt = prompt();
    type_in(&mut prompt, "mem");

    assert_eq!(prompt.handle_key(KeyCode::Esc), LimitKey::Close);
}

#[test]
fn a_line_has_a_length_limit_and_control_characters_do_not_enter_it() {
    let mut prompt = prompt();

    type_in(&mut prompt, &"x".repeat(100));
    assert_eq!(prompt.text.chars().count(), MAX_TYPED);

    let mut prompt = self::prompt();
    prompt.handle_key(KeyCode::Char('\u{7}'));
    assert_eq!(prompt.text, "");
}

#[test]
fn keys_that_are_not_text_do_nothing_while_typing() {
    let mut prompt = prompt();
    type_in(&mut prompt, "mem");

    for code in [KeyCode::Down, KeyCode::Tab, KeyCode::F(1)] {
        assert_eq!(prompt.handle_key(code), LimitKey::Nothing);
    }

    assert_eq!(prompt.text, "mem");
}
