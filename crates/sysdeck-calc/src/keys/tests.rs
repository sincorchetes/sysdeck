use crossterm::event::{KeyEventKind, KeyEventState};

use super::*;
use crate::DecimalMark;

fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
    KeyEvent {
        code,
        modifiers,
        kind: KeyEventKind::Press,
        state: KeyEventState::NONE,
    }
}

fn plain(code: KeyCode) -> Option<Action> {
    action_of(key(code, KeyModifiers::NONE))
}

#[test]
fn every_key_that_does_something_asks_for_it() {
    assert_eq!(plain(KeyCode::Char('7')), Some(Action::Type('7')));
    assert_eq!(plain(KeyCode::Char('y')), Some(Action::Type('y')));
    assert_eq!(plain(KeyCode::Char('q')), Some(Action::Type('q')));
    assert_eq!(plain(KeyCode::Backspace), Some(Action::Backspace));
    assert_eq!(plain(KeyCode::Enter), Some(Action::Submit));
    assert_eq!(plain(KeyCode::Esc), Some(Action::Escape));
    assert_eq!(plain(KeyCode::Up), Some(Action::Older));
    assert_eq!(plain(KeyCode::Down), Some(Action::Newer));
    assert_eq!(plain(KeyCode::F(2)), Some(Action::ToggleView));
    // Tab and the arrows over the keys are for the panel, which knows where they are.
    assert_eq!(plain(KeyCode::Tab), None);
    assert_eq!(plain(KeyCode::BackTab), None);
    assert_eq!(plain(KeyCode::F(1)), None);
    assert_eq!(plain(KeyCode::Left), None);
}

#[test]
fn the_equals_sign_asks_for_the_result_as_enter_does_and_is_never_typed() {
    assert_eq!(plain(KeyCode::Char('=')), Some(Action::Submit));
    let shift = action_of(key(KeyCode::Char('='), KeyModifiers::SHIFT));
    assert_eq!(shift, Some(Action::Submit));
    let control = action_of(key(KeyCode::Char('='), KeyModifiers::CONTROL));
    assert_eq!(control, None);
    let mut calculator = Calculator::new(DecimalMark::Dot);
    for action in [
        Action::Type('2'),
        Action::Type('+'),
        Action::Type('3'),
        Action::Submit,
    ] {
        calculator.act(action);
    }
    assert_eq!(calculator.on_show(), Some("5"));
}

#[test]
fn the_commands_are_control_keys_and_shift_is_just_a_capital() {
    let control = |c| action_of(key(KeyCode::Char(c), KeyModifiers::CONTROL));
    assert_eq!(control('y'), Some(Action::Copy));
    assert_eq!(control('u'), Some(Action::ClearLine));
    assert_eq!(control('c'), None);
    assert_eq!(control('1'), None);
    let shift = action_of(key(KeyCode::Char('('), KeyModifiers::SHIFT));
    assert_eq!(shift, Some(Action::Type('(')));
    let alt = |c| action_of(key(KeyCode::Char(c), KeyModifiers::ALT));
    assert_eq!(alt('y'), None);
    assert_eq!(alt('1'), None);
    let both = KeyModifiers::CONTROL | KeyModifiers::ALT;
    assert_eq!(action_of(key(KeyCode::Char('y'), both)), None);
}

#[test]
fn an_action_does_what_its_name_says() {
    let mut calculator = Calculator::new(DecimalMark::Dot);
    for action in [
        Action::Type('1'),
        Action::Type('+'),
        Action::Type('2'),
        Action::Backspace,
        Action::Type('3'),
        Action::Submit,
    ] {
        calculator.act(action);
    }
    assert_eq!(
        calculator.history().back(0).map(|e| e.shown.as_str()),
        Some("4")
    );
    calculator.act(Action::Older);
    assert_eq!(calculator.input(), "1+3");
    calculator.act(Action::Newer);
    assert_eq!(calculator.input(), "");
    calculator.act(Action::Type('9'));
    calculator.act(Action::ClearLine);
    assert_eq!(calculator.input(), "");
    calculator.act(Action::Copy);
    assert_eq!(calculator.take_copy().as_deref(), Some("4"));
    calculator.act(Action::Escape);
    assert!(calculator.take_release());
}

#[test]
fn each_command_needs_control_and_no_alt_and_is_a_letter_without_them() {
    for (letter, command) in [
        ('y', Action::Copy),
        ('u', Action::ClearLine),
        ('t', Action::CycleAngle),
        ('p', Action::MemoryAdd),
        ('n', Action::MemorySubtract),
        ('k', Action::MemoryClear),
    ] {
        let with = |modifiers| action_of(key(KeyCode::Char(letter), modifiers));
        assert_eq!(with(KeyModifiers::NONE), Some(Action::Type(letter)));
        assert_eq!(with(KeyModifiers::SHIFT), Some(Action::Type(letter)));
        assert_eq!(with(KeyModifiers::CONTROL), Some(command));
        assert_eq!(
            with(KeyModifiers::CONTROL | KeyModifiers::SHIFT),
            Some(command)
        );
        assert_eq!(with(KeyModifiers::ALT), None);
        assert_eq!(with(KeyModifiers::CONTROL | KeyModifiers::ALT), None);
    }
}
