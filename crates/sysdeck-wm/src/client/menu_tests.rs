//! Who may keep the keyboard for a menu: only the bar, and only its menu.

use super::*;

#[test]
fn only_the_bar_may_keep_the_keyboard_and_only_for_its_menu() {
    let bar = ClientState::bar();
    // The menu of the bar, by its name; the strip of the bar and any other layer, no.
    assert!(bar.may_take_the_keyboard_for_a_menu(BAR_MENU));
    assert!(!bar.may_take_the_keyboard_for_a_menu("sysdeck-bar"));
    assert!(!bar.may_take_the_keyboard_for_a_menu("sysdeck-bar-tip"));
    assert!(!bar.may_take_the_keyboard_for_a_menu(""));
    // The menu is not a way to ask for a password: that is still for the ones that ask.
    assert!(!bar.may_take_the_keyboard());
}

#[test]
fn a_program_that_is_not_the_bar_gets_nothing_by_naming_its_layer_like_the_menu() {
    for other in [
        ClientState::default(),
        ClientState::notifier(),
        ClientState::agent(),
        ClientState::shot(),
        ClientState::portal(),
        ClientState::locker(),
        ClientState::recorder(),
        ClientState::sandboxed(),
    ] {
        assert!(!other.may_take_the_keyboard_for_a_menu(BAR_MENU));
    }
}
