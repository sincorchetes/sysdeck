use super::*;

fn screen(value: u32, max: u32) -> Device {
    Device {
        subsystem: Subsystem::Backlight,
        name: "intel_backlight".into(),
        kind: "raw".into(),
        value,
        max,
    }
}

fn keyboard(value: u32, max: u32) -> Device {
    Device {
        subsystem: Subsystem::Leds,
        name: "asus::kbd_backlight".into(),
        kind: String::new(),
        value,
        max,
    }
}

#[test]
fn the_percent_is_rounded_and_never_over_a_hundred() {
    assert_eq!(screen(0, 100).percent(), 0);
    assert_eq!(screen(96000, 96000).percent(), 100);
    assert_eq!(screen(48000, 96000).percent(), 50);
    assert_eq!(screen(1, 3).percent(), 33);
    assert_eq!(screen(500, 100).percent(), 100, "a value over the maximum");
    assert_eq!(screen(5, 0).percent(), 0, "a light with no maximum");
}

#[test]
fn a_screen_is_never_turned_off_but_a_keyboard_may_be() {
    assert_eq!(screen(50, 100).minimum(), 1);
    assert_eq!(
        screen(5000, 96000).minimum(),
        960,
        "one percent of a big range"
    );
    assert_eq!(screen(1, 1).minimum(), 1);
    assert_eq!(keyboard(1, 3).minimum(), 0);
    assert_eq!(screen(50, 100).clamp(0), 1);
    assert_eq!(screen(50, 100).clamp(1000), 100);
    assert_eq!(keyboard(1, 3).clamp(0), 0);
}

#[test]
fn a_percent_is_a_value_of_the_range_and_inside_it() {
    assert_eq!(screen(1, 96000).at_percent(50), 48000);
    assert_eq!(screen(1, 96000).at_percent(100), 96000);
    assert_eq!(screen(1, 96000).at_percent(0), 960, "not off");
    assert_eq!(
        screen(1, 96000).at_percent(900),
        96000,
        "more than all is all"
    );
    assert_eq!(keyboard(1, 3).at_percent(0), 0);
}

#[test]
fn a_step_is_five_percent_for_a_big_range_and_one_level_for_a_small_one() {
    assert_eq!(screen(48000, 96000).stepped(1), 52800);
    assert_eq!(screen(48000, 96000).stepped(-1), 43200);
    assert_eq!(screen(96000, 96000).stepped(1), 96000, "the top is the top");
    assert_eq!(
        screen(960, 96000).stepped(-1),
        960,
        "and the bottom is not off"
    );
    assert_eq!(keyboard(1, 3).stepped(1), 2);
    assert_eq!(keyboard(1, 3).stepped(-1), 0);
    assert_eq!(keyboard(0, 3).stepped(-1), 0);
    assert_eq!(keyboard(3, 3).stepped(1), 3);
}

#[test]
fn the_words_for_logind_are_the_two_it_knows() {
    assert_eq!(Subsystem::Backlight.word(), "backlight");
    assert_eq!(Subsystem::Leds.word(), "leds");
}

#[test]
fn a_text_from_sys_is_cleaned_and_bounded() {
    assert_eq!(clean("a\u{1b}[2Jb"), "a?[2Jb");
    assert_eq!(clean(&"x".repeat(500)).len(), 64);
}
