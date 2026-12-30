//! What the server tells: the output, the seat, the window and the keyboard.

use super::client::connected;
use super::raw::{Keyboard, Output};

/// The numbers of the protocol for the states of a window, and for the flags of a mode.
const FULLSCREEN: u32 = 2;
const ACTIVATED: u32 = 4;
const CURRENT_AND_PREFERRED: u32 = 3;
const KEYBOARD: u32 = 2;

/// A key as evdev numbers it: `a`, and the left Control.
const A: u32 = 30;
const CONTROL: u32 = 29;

#[test]
fn the_output_says_its_mode_its_scale_and_its_name_and_then_that_it_is_done() {
    let mut client = connected();
    let _output = client.output();
    client.roundtrip().unwrap();
    assert_eq!(
        client.raw.output,
        [
            Output::Geometry("sysdeck".into(), "kiosk".into()),
            Output::Mode {
                flags: CURRENT_AND_PREFERRED,
                width: 800,
                height: 400,
                refresh: 60_000
            },
            Output::Scale(1),
            Output::Name("kiosk-1".into()),
            Output::Description("the screen of the login".into()),
            Output::Done,
        ]
    );
}

#[test]
fn the_seat_says_it_has_a_keyboard_and_its_name() {
    let mut client = connected();
    client.roundtrip().unwrap();
    assert_eq!(client.raw.capabilities, Some(KEYBOARD));
    assert_eq!(client.raw.seat_name.as_deref(), Some("seat0"));
}

#[test]
fn the_window_is_told_the_size_of_the_output_and_that_it_is_fullscreen_and_active() {
    let mut client = connected();
    let _window = client.window();
    assert_eq!(
        client.raw.configured,
        [(800, 400, vec![FULLSCREEN, ACTIVATED])]
    );
}

#[test]
fn a_keyboard_is_given_its_keymap_and_how_to_repeat_and_goes_to_the_window_that_is_there() {
    let mut client = connected();
    let _keyboard = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    // No window yet: no focus.
    assert!(matches!(client.raw.keyboard[0], Keyboard::Keymap(size) if size > 100));
    assert_eq!(
        client.raw.keyboard[1],
        Keyboard::Repeat {
            rate: 25,
            delay: 600
        }
    );
    assert_eq!(client.raw.keyboard.len(), 2);
    // The window comes after the keyboard: it is told then.
    let _window = client.window();
    assert!(
        matches!(client.raw.keyboard[2], Keyboard::Enter(_)),
        "{:?}",
        client.raw.keyboard
    );
    // A keyboard that is asked for when the window is there is given the focus at once.
    let mut client = connected();
    let _window = client.window();
    let _keyboard = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    assert!(
        matches!(
            client.raw.keyboard[client.raw.keyboard.len() - 2..],
            [Keyboard::Enter(_), Keyboard::Modifiers { depressed: 0, .. }]
        ),
        "{:?}",
        client.raw.keyboard
    );
}

#[test]
fn the_keys_of_the_machine_arrive_in_order_with_serials_that_grow_and_the_time_they_were_given() {
    let mut client = connected();
    let _window = client.window();
    let _keyboard = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    client.served.key(A, true);
    client.served.key(A, false);
    while client.raw.keyboard.len() < 6 {
        client.roundtrip().unwrap();
    }
    let events = &client.raw.keyboard;
    let Keyboard::Enter(entered) = events[2] else {
        panic!("{events:?}");
    };
    // The modifiers follow the enter, with its serial and nothing held.
    assert!(
        matches!(events[3], Keyboard::Modifiers { serial, depressed: 0 } if serial == entered),
        "{events:?}"
    );
    let Keyboard::Key {
        serial: down,
        time,
        key,
        pressed: true,
    } = events[4]
    else {
        panic!("{events:?}");
    };
    let Keyboard::Key {
        serial: up,
        pressed: false,
        ..
    } = events[5]
    else {
        panic!("{events:?}");
    };
    assert_eq!((time, key), (1, A));
    assert!(entered < down && down < up, "{entered} {down} {up}");
    // `a` is not a modifier: nothing more was said of them.
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Keyboard::Modifiers { .. }))
            .count(),
        1,
        "{events:?}"
    );
}

#[test]
fn a_modifier_is_told_after_its_key_and_only_when_it_changes() {
    let mut client = connected();
    let _window = client.window();
    let _keyboard = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    client.served.key(CONTROL, true);
    client.served.key(A, true);
    while client.raw.keyboard.len() < 7 {
        client.roundtrip().unwrap();
    }
    let events = &client.raw.keyboard;
    assert!(
        matches!(
            events[4],
            Keyboard::Key {
                key: CONTROL,
                pressed: true,
                ..
            }
        ),
        "{events:?}"
    );
    let Keyboard::Modifiers { depressed, .. } = events[5] else {
        panic!("{events:?}");
    };
    assert_eq!(depressed, 4, "the bit of Control");
    assert!(
        matches!(events[6], Keyboard::Key { key: A, .. }),
        "{events:?}"
    );
    assert_eq!(
        events.len(),
        7,
        "no change of modifiers with `a`: {events:?}"
    );
}

#[test]
fn a_key_with_no_window_or_no_keyboard_is_dropped() {
    let mut client = connected();
    let _keyboard = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    client.served.key(A, true);
    let _window = client.window();
    assert!(
        client
            .raw
            .keyboard
            .iter()
            .all(|e| !matches!(e, Keyboard::Key { .. })),
        "{:?}",
        client.raw.keyboard
    );
    // A keyboard that was let go hears nothing more.
    let mut client = connected();
    let _window = client.window();
    let keyboard = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    keyboard.release();
    client.roundtrip().unwrap();
    let before = client.raw.keyboard.len();
    client.served.key(A, true);
    client.roundtrip().unwrap();
    client.roundtrip().unwrap();
    assert_eq!(client.raw.keyboard.len(), before);
}

#[test]
fn a_key_that_is_not_in_the_keymap_is_said_all_the_same_and_one_that_cannot_be_is_dropped() {
    let mut client = connected();
    let _window = client.window();
    let _keyboard = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    client.served.key(u32::MAX, true);
    client.served.key(A, true);
    while !client
        .raw
        .keyboard
        .iter()
        .any(|e| matches!(e, Keyboard::Key { key: A, .. }))
    {
        client.roundtrip().unwrap();
    }
    assert!(
        client
            .raw
            .keyboard
            .iter()
            .all(|e| !matches!(e, Keyboard::Key { key: u32::MAX, .. }))
    );
}

#[test]
fn a_keyboard_that_is_let_go_is_not_held_and_the_others_are() {
    let mut client = connected();
    let first = client.seat.get_keyboard(&client.qh(), ());
    let _second = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    assert_eq!(client.served.keyboards(), 2);
    first.release();
    client.roundtrip().unwrap();
    assert_eq!(client.served.keyboards(), 1);
}

#[test]
fn the_keyboard_that_stays_is_the_one_that_hears_the_keys() {
    let mut client = connected();
    let _window = client.window();
    let first = client.seat.get_keyboard(&client.qh(), ());
    let _second = client.seat.get_keyboard(&client.qh(), ());
    client.roundtrip().unwrap();
    first.release();
    client.roundtrip().unwrap();
    client.served.key(A, true);
    for _ in 0..20 {
        client.roundtrip().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let keys = client
        .raw
        .keyboard
        .iter()
        .filter(|e| matches!(e, Keyboard::Key { key: A, .. }))
        .count();
    assert_eq!(keys, 1, "{:?}", client.raw.keyboard);
}
