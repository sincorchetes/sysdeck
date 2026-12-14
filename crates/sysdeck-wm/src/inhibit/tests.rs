use super::*;

#[test]
fn the_keys_are_given_only_with_the_keyboard_a_full_screen_and_no_taking_back() {
    assert!(granted(true, true, false));
    assert!(!granted(false, true, false));
    assert!(!granted(true, false, false));
    assert!(!granted(true, true, true));
    assert!(!granted(false, false, false));
}
