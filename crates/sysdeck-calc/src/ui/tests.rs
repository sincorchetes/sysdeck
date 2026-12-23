#![allow(clippy::unwrap_used)]

use super::*;

fn at(label: &str) -> usize {
    (0..KEYS)
        .find(|&index| key_of(index).unwrap().label == label)
        .unwrap()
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
fn the_places_of_the_screen_are_the_ones_of_the_last_area_drawn() {
    let mut ui = Ui::default();
    assert_eq!(ui.hit(0, 0), None);
    ui.set_area(Rect::new(5, 3, 60, 20));
    // The corner of the area is the first cell of the display, and the answer is its third line.
    assert_eq!(ui.hit(5, 3), None);
    assert_eq!(ui.hit(5, 5), Some(Hit::Answer));
    assert_eq!(ui.hit(64, 5), Some(Hit::Answer));
    assert_eq!(ui.hit(65, 5), None);
    assert_eq!(ui.hit(4, 5), None);
    assert_eq!(ui.hit(30, 2), None);
    let first = layout(60, 20, View::Basic).keys[0].area;
    assert_eq!(ui.hit(5 + first.x, 3 + first.y), Some(Hit::Key(0)));
    assert_eq!(ui.hit(5 + first.x, 3 + first.y + 1), None);
    let last_row = 3 + 20 - 1;
    assert_eq!(ui.hit(30, last_row), None);
    assert_eq!(ui.hit(30, last_row + 1), None);
}

#[test]
fn the_mouse_can_choose_the_selected_key() {
    let mut ui = Ui::default();
    ui.select(at("9"));
    assert_eq!(ui.selected(), at("9"));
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
    // The keys of the scientific block too: the shortcuts light them.
    assert_eq!(key_of_action(Action::ToggleView), Some(at("Sci")));
    assert_eq!(key_of_action(Action::CycleAngle), Some(at("DEG")));
    assert_eq!(key_of_action(Action::MemoryAdd), Some(at("M+")));
    assert_eq!(key_of_action(Action::MemorySubtract), Some(at("M−")));
    assert_eq!(key_of_action(Action::MemoryClear), Some(at("MC")));
    assert_eq!(key_of_action(Action::Type('e')), Some(at("e")));
    assert_eq!(key_of_action(Action::Type('π')), Some(at("π")));
}

#[test]
fn a_selected_key_that_the_blocks_drawn_do_not_have_gives_way_to_the_equals_key() {
    let equals = at("=");
    let mut ui = Ui::default();
    ui.select(at("sin"));
    // The basic keypad alone has no `sin`.
    ui.set_arrangement(Arrangement::Basic);
    assert_eq!(ui.selected(), equals);
    // A key that is there stays, in every arrangement.
    for arrangement in [Arrangement::Basic, Arrangement::Wide, Arrangement::Stacked] {
        ui.select(at("7"));
        ui.set_arrangement(arrangement);
        assert_eq!(ui.selected(), at("7"), "{arrangement:?}");
    }
    ui.select(at("sin"));
    ui.set_arrangement(Arrangement::Wide);
    assert_eq!(ui.selected(), at("sin"));
    ui.set_arrangement(Arrangement::Stacked);
    assert_eq!(ui.selected(), at("sin"));
}

#[test]
fn the_mouse_looks_a_click_up_in_the_layout_of_the_view_that_was_drawn() {
    let mut ui = Ui::default();
    ui.set_area(Rect::new(0, 0, 100, 24));
    let sin = layout(100, 24, View::Scientific).keys[at("sin")].area;
    ui.set_view(View::Basic);
    assert_eq!(ui.hit(sin.x, sin.y), None);
    ui.set_view(View::Scientific);
    assert_eq!(ui.hit(sin.x, sin.y), Some(Hit::Key(at("sin"))));
    assert_eq!(ui.hit(5, 3), Some(Hit::View));
}

#[test]
fn the_arrows_move_over_the_grid_of_the_arrangement_that_was_drawn() {
    let acos = BASIC.len() + 4;
    let mut ui = Ui::default();
    ui.go(Way::Left);
    assert_eq!(ui.selected(), 0);
    ui.set_arrangement(Arrangement::Wide);
    ui.go(Way::Left);
    assert_eq!(ui.selected(), acos);
    ui.go(Way::Right);
    assert_eq!(ui.selected(), 0);
    let mut stacked = Ui::default();
    stacked.set_arrangement(Arrangement::Stacked);
    stacked.go(Way::Up);
    assert_eq!(stacked.selected(), BASIC.len() + 15);
}
