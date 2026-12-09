use super::*;

fn light(subsystem: Subsystem, name: &str, value: u32, max: u32) -> Device {
    Device {
        subsystem,
        name: name.to_owned(),
        kind: String::new(),
        value,
        max,
    }
}

fn machine() -> Vec<Device> {
    vec![
        light(Subsystem::Backlight, "intel_backlight", 50, 100),
        light(Subsystem::Leds, "asus::kbd_backlight", 1, 3),
    ]
}

fn value(command: Option<Command>) -> (Subsystem, u32) {
    match command {
        Some(Command::Set {
            subsystem, value, ..
        }) => (subsystem, value),
        other => panic!("not a change: {other:?}"),
    }
}

#[test]
fn the_words_of_a_key_bind_are_understood_and_no_others() {
    assert_eq!(Light::parse("screen-up"), Some((Light::Screen, 1)));
    assert_eq!(Light::parse("keyboard-down"), Some((Light::Keyboard, -1)));
    for word in [
        "",
        "screen",
        "screen-left",
        "mouse-up",
        "up",
        "screen-up-up",
    ] {
        assert_eq!(Light::parse(word), None, "{word:?}");
    }
}

#[test]
fn a_screen_goes_five_percent_and_a_keyboard_one_level() {
    assert_eq!(
        value(plan(&machine(), Light::Screen, 1)),
        (Subsystem::Backlight, 55)
    );
    assert_eq!(
        value(plan(&machine(), Light::Keyboard, -1)),
        (Subsystem::Leds, 0)
    );
}

#[test]
fn a_screen_is_never_turned_off_by_the_key() {
    let lights = [light(Subsystem::Backlight, "intel_backlight", 2, 100)];

    assert_eq!(
        value(plan(&lights, Light::Screen, -1)),
        (Subsystem::Backlight, 1)
    );
}

#[test]
fn a_machine_without_that_light_asks_nothing() {
    let lights = [light(Subsystem::Backlight, "intel_backlight", 50, 100)];

    assert_eq!(plan(&lights, Light::Keyboard, 1), None);
    assert_eq!(plan(&[], Light::Screen, 1), None);
}
