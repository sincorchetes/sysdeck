#![allow(clippy::unwrap_used)]

use super::*;

fn at(label: &str) -> usize {
    BASIC.iter().position(|key| key.label == label).unwrap()
}

#[test]
fn it_starts_on_the_line_with_the_first_key_selected_and_nothing_lit() {
    let ui = Ui::default();
    assert_eq!(ui.zone(), Zone::Line);
    assert_eq!(ui.selected(), 0);
    assert_eq!(ui.pressed(), None);
    assert!(!ui.on_keypad());
}

#[test]
fn tab_goes_to_the_keys_and_back_only_while_there_are_keys() {
    let mut ui = Ui::default();
    ui.switch_zone();
    assert_eq!(ui.zone(), Zone::Line);
    ui.set_shown(true);
    ui.switch_zone();
    assert_eq!(ui.zone(), Zone::Keypad);
    assert!(ui.on_keypad());
    ui.switch_zone();
    assert_eq!(ui.zone(), Zone::Line);
    assert!(!ui.on_keypad());
}

#[test]
fn when_the_keys_go_the_line_has_the_arrows_again() {
    let mut ui = Ui::default();
    ui.set_shown(true);
    ui.switch_zone();
    ui.set_shown(false);
    assert_eq!(ui.zone(), Zone::Line);
    assert!(!ui.on_keypad());
    ui.set_shown(true);
    assert_eq!(ui.zone(), Zone::Line);
}

#[test]
fn escape_gives_the_line_back_and_keeps_the_selection() {
    let mut ui = Ui::default();
    ui.set_shown(true);
    ui.switch_zone();
    ui.go(Way::Down);
    ui.back_to_line();
    assert_eq!(ui.zone(), Zone::Line);
    assert_eq!(ui.selected(), at("7"));
}

#[test]
fn the_arrows_move_the_selection_over_the_keys() {
    let mut ui = Ui::default();
    ui.go(Way::Down);
    assert_eq!(ui.selected(), at("7"));
    ui.go(Way::Right);
    assert_eq!(ui.selected(), at("8"));
    ui.go(Way::Up);
    assert_eq!(ui.selected(), at("("));
    ui.go(Way::Up);
    assert_eq!(ui.selected(), at("("));
}

#[test]
fn a_key_is_lit_until_another_is_or_none() {
    let mut ui = Ui::default();
    ui.light(Some(3));
    assert_eq!(ui.pressed(), Some(3));
    ui.light(Some(5));
    assert_eq!(ui.pressed(), Some(5));
    ui.light(None);
    assert_eq!(ui.pressed(), None);
}

#[test]
fn a_character_lights_the_key_that_says_or_types_it() {
    for (c, label) in [
        ('7', "7"),
        ('+', "+"),
        ('(', "("),
        ('^', "^"),
        ('!', "!"),
        ('÷', "÷"),
        ('/', "÷"),
        ('×', "×"),
        ('*', "×"),
        ('−', "−"),
        ('-', "−"),
        ('=', "="),
    ] {
        assert_eq!(key_of_char(c), Some(at(label)), "{c}");
    }
    assert_eq!(key_of_char('.'), Some(at(".")));
    assert_eq!(key_of_char(','), Some(at(".")));
    assert_eq!(key_of_char('x'), None);
    assert_eq!(key_of_char(' '), None);
}

#[test]
fn an_action_lights_the_key_that_asks_for_it() {
    assert_eq!(key_of_action(Action::Backspace), Some(at("⌫")));
    assert_eq!(key_of_action(Action::Submit), Some(at("=")));
    assert_eq!(key_of_action(Action::ClearLine), Some(at("C")));
    assert_eq!(key_of_action(Action::Type('5')), Some(at("5")));
    assert_eq!(key_of_action(Action::Older), None);
    assert_eq!(key_of_action(Action::ToggleView), None);
}
