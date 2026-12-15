#![allow(clippy::unwrap_used)]

use super::super::WmConf;
use super::*;

fn input(text: &str) -> Input {
    WmConf::parse(text).unwrap().input().clone()
}

fn wrong(text: &str) -> String {
    WmConf::parse(text).unwrap_err().remove(0).what
}

#[test]
fn nothing_said_is_nothing_changed() {
    assert_eq!(input("# nothing\n"), Input::default());
    assert_eq!(input("bind mod+x lock\n"), Input::default());
}

#[test]
fn the_keyboard_has_layouts_variants_options_and_a_repeat() {
    let keyboard = input(
        "keyboard layout us,es\nkeyboard variant \",\"\nkeyboard options grp:alt_shift_toggle,caps:escape\nkeyboard repeat 30 400\n",
    )
    .keyboard;
    assert_eq!(keyboard.layout.as_deref(), Some("us,es"));
    assert_eq!(keyboard.variant.as_deref(), Some(","));
    assert_eq!(
        keyboard.options.as_deref(),
        Some("grp:alt_shift_toggle,caps:escape")
    );
    assert_eq!(keyboard.repeat, Some((30, 400)));
    assert_eq!(
        input("keyboard layout \"\"\n").keyboard.layout.as_deref(),
        Some("")
    );
}

#[test]
fn a_touchpad_and_a_mouse_have_their_own_settings() {
    let all = input(
        "touchpad tap off\ntouchpad natural-scroll on\ntouchpad accel-profile adaptive\ntouchpad accel-speed 0.3\ntouchpad disable-while-typing on\ntouchpad click-method fingers\ntouchpad scroll-method two-finger\nmouse accel-profile flat\nmouse left-handed on\nmouse middle-emulation on\n",
    );
    assert_eq!(all.touchpad.tap, Some(false));
    assert_eq!(all.touchpad.natural_scroll, Some(true));
    assert_eq!(all.touchpad.accel, Some(Accel::Adaptive));
    assert_eq!(all.touchpad.speed, Some(300));
    assert_eq!(all.touchpad.disable_while_typing, Some(true));
    assert_eq!(all.touchpad.click, Some(Click::Fingers));
    assert_eq!(all.touchpad.scroll, Some(Scroll::TwoFinger));
    assert_eq!(all.mouse.accel, Some(Accel::Flat));
    assert_eq!(all.mouse.left_handed, Some(true));
    assert_eq!(all.mouse.middle_emulation, Some(true));
    assert_eq!(
        all.mouse.tap, None,
        "what is said of the touchpad is not said of the mouse"
    );
}

#[test]
fn the_last_line_about_a_setting_is_the_one_that_stands() {
    assert_eq!(
        input("touchpad tap on\ntouchpad tap off\n").touchpad.tap,
        Some(false)
    );
}

#[test]
fn the_speed_is_a_number_from_minus_one_to_one() {
    for (text, thousandths) in [
        ("-1", -1000),
        ("1", 1000),
        ("0", 0),
        ("-0.25", -250),
        ("0.1234", 123),
    ] {
        let found = input(&format!("mouse accel-speed {text}\n")).mouse.speed;
        assert_eq!(found, Some(thousandths), "{text}");
    }
    for bad in ["1.1", "-1.5", "fast", "NaN", "inf", ""] {
        assert!(
            WmConf::parse(&format!("mouse accel-speed \"{bad}\"\n")).is_err(),
            "{bad:?}"
        );
    }
}

#[test]
fn the_repeat_is_in_its_range() {
    assert!(WmConf::parse("keyboard repeat 1 100\nkeyboard repeat 100 2000\n").is_ok());
    for bad in [
        "0 400", "101 400", "30 99", "30 2001", "x 400", "30", "30 400 1",
    ] {
        assert!(
            WmConf::parse(&format!("keyboard repeat {bad}\n")).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn what_is_not_a_name_of_xkb_or_a_word_of_the_list_is_refused() {
    assert!(wrong("keyboard layout \"us;rm -rf\"\n").contains("names of xkb"));
    assert!(wrong("keyboard layout \"us es\"\n").contains("names of xkb"));
    assert!(WmConf::parse(&format!("keyboard layout {}\n", "a".repeat(129))).is_err());
    assert!(wrong("touchpad tap maybe\n").contains("on or off"));
    assert!(wrong("touchpad accel-profile sharp\n").contains("flat or adaptive"));
    assert!(wrong("touchpad scroll-method wheel\n").contains("two-finger"));
    assert!(wrong("touchpad click-method taps\n").contains("areas or fingers"));
}

#[test]
fn a_setting_that_does_not_exist_or_has_the_wrong_number_of_values_is_refused() {
    assert!(wrong("keyboard model pc105\n").contains("not a setting of the keyboard"));
    assert!(wrong("touchpad gestures on\n").contains("not a setting of a pointer"));
    assert!(wrong("touchpad tap\n").contains("needs a setting and its value"));
    assert!(wrong("mouse tap on off\n").contains("needs a setting and its value"));
    assert!(wrong("keyboard\n").contains("needs a setting"));
    assert!(wrong("keyboard layout us es\n").contains("takes one value"));
    assert!(wrong("keyboard repeat 30\n").contains("rate and a delay"));
}

#[test]
fn a_line_with_a_mistake_makes_the_whole_file_unused_even_with_good_settings() {
    assert!(WmConf::parse("touchpad tap off\ntouchpad nonsense on\n").is_err());
}
