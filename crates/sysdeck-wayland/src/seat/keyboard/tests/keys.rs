// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the keyboard tells the program, through a compositor of the test.

use super::*;

#[test]
fn a_key_is_the_symbol_and_the_text_that_the_keymap_says() {
    let mut setup = setup();
    let surface = setup.ready();
    setup.does(KeyMove::Key(KEY_A, true));
    setup.does(KeyMove::Key(KEY_A, false));
    setup.does(KeyMove::Key(KEY_ESC, true));
    setup.roundtrip();
    assert_eq!(setup.app.entered, [surface]);
    let a = &setup.app.pressed[0];
    assert_eq!(
        (a.keysym, a.utf8.as_deref(), a.raw_code),
        (Keysym::a, Some("a"), KEY_A)
    );
    assert_eq!(setup.app.released[0].keysym, Keysym::a);
    let escape = &setup.app.pressed[1];
    assert_eq!(
        (escape.keysym, escape.utf8.as_deref()),
        (Keysym::Escape, Some("\u{1b}"))
    );
}

#[test]
fn what_is_held_changes_what_a_key_is_and_is_told() {
    let mut setup = setup();
    setup.ready();
    // Shift is the first of the modifiers (bit 0), Control the third (bit 2).
    setup.does(KeyMove::Modifiers(1, 0, 0, 0));
    setup.does(KeyMove::Key(KEY_A, true));
    setup.does(KeyMove::Modifiers(4, 0, 0, 0));
    setup.does(KeyMove::Modifiers(0, 0, 0, 0));
    setup.roundtrip();
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let control = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    assert_eq!(setup.app.modifiers, [shift, control, Modifiers::default()]);
    assert_eq!(setup.app.pressed[0].keysym, Keysym::A);
    assert_eq!(setup.app.pressed[0].utf8.as_deref(), Some("A"));
}

#[test]
fn the_other_modifiers_are_told_by_their_names() {
    let mut setup = setup();
    setup.ready();
    // Lock (caps), Mod1 (alt), Mod2 (num lock), Mod4 (logo): bits 1, 3, 4 and 6.
    for (bits, expected) in [
        (
            2,
            Modifiers {
                caps_lock: true,
                ..Modifiers::default()
            },
        ),
        (
            8,
            Modifiers {
                alt: true,
                ..Modifiers::default()
            },
        ),
        (
            16,
            Modifiers {
                num_lock: true,
                ..Modifiers::default()
            },
        ),
        (
            64,
            Modifiers {
                logo: true,
                ..Modifiers::default()
            },
        ),
    ] {
        setup.does(KeyMove::Modifiers(0, 0, bits, 0));
        setup.roundtrip();
        assert_eq!(setup.app.modifiers.last(), Some(&expected), "{bits}");
    }
}

#[test]
fn before_there_is_a_keymap_a_key_is_not_told() {
    let mut setup = setup();
    setup.keyboard();
    setup.does(KeyMove::Key(KEY_A, true));
    setup.does(KeyMove::Modifiers(1, 0, 0, 0));
    setup.roundtrip();
    assert!(setup.app.pressed.is_empty());
    assert!(setup.app.modifiers.is_empty());
}

#[test]
fn a_keymap_that_is_not_one_that_can_be_used_is_left_alone_and_never_a_panic() {
    let mut setup = setup();
    setup.keyboard();
    let good = file();
    let size = |bytes: &[u8]| u32::try_from(bytes.len()).unwrap();
    let mut with_zero_inside = good.clone();
    with_zero_inside[10] = 0;
    let mut two_zeros_at_the_end = good.clone();
    two_zeros_at_the_end.push(0);
    let mut not_text = good.clone();
    not_text[10] = 0xff;
    let too_big = u32::try_from(MOST_KEYMAP + 1).unwrap();
    for (bytes, said, format) in [
        (with_zero_inside.clone(), size(&with_zero_inside), 1),
        (two_zeros_at_the_end.clone(), size(&two_zeros_at_the_end), 1),
        (not_text.clone(), size(&not_text), 1),
        (good.clone(), size(&good) + 5, 1),
        (good.clone(), 0, 1),
        (good.clone(), too_big, 1),
        (good.clone(), size(&good), 0),
        (b"this is not a keymap\0".to_vec(), 21, 1),
        (Vec::new(), 1, 1),
    ] {
        setup.does(KeyMove::Keymap(bytes, said, format));
    }
    setup.does(KeyMove::Key(KEY_A, true));
    setup.roundtrip();
    assert!(setup.app.pressed.is_empty(), "no keymap was taken");
    // And a good one after all of them is taken.
    setup.does(KeyMove::Keymap(good.clone(), size(&good), 1));
    setup.does(KeyMove::Key(KEY_A, true));
    setup.roundtrip();
    assert_eq!(setup.app.pressed.len(), 1);
}

#[test]
fn a_keymap_without_its_ending_zero_is_taken_and_a_new_one_replaces_the_old() {
    let mut setup = setup();
    setup.keyboard();
    let text = KEYMAP.as_bytes().to_vec();
    let size = u32::try_from(text.len()).unwrap();
    setup.does(KeyMove::Keymap(text, size, 1));
    setup.does(KeyMove::Key(KEY_A, true));
    setup.roundtrip();
    assert_eq!(setup.app.pressed.len(), 1);
    // The next keymap has the letter on another key: `a` is a space.
    let other = KEYMAP.replace("[ a, A ]", "[ space, space ]");
    let size = u32::try_from(other.len()).unwrap();
    setup.does(KeyMove::Keymap(other.into_bytes(), size, 1));
    setup.does(KeyMove::Key(KEY_A, true));
    setup.roundtrip();
    assert_eq!(setup.app.pressed[1].keysym, Keysym::space);
}

#[test]
fn how_a_key_repeats_is_told_cut_to_what_makes_sense() {
    let mut setup = setup();
    setup.keyboard();
    for (rate, delay) in [(25, 600), (5_000, 99_999), (-1, -1), (0, 0)] {
        setup.does(KeyMove::Repeat(rate, delay));
    }
    setup.roundtrip();
    let told: Vec<_> = setup
        .app
        .repeats
        .iter()
        .map(|i| (i.rate, i.delay))
        .collect();
    assert_eq!(told, [(25, 600), (MOST_RATE, MOST_DELAY), (0, 0), (0, 0)]);
}

#[test]
fn the_keys_that_repeat_are_those_that_the_keymap_says() {
    let mut setup = setup();
    let keyboard = setup.keyboard().as_proxy().clone();
    let size = u32::try_from(file().len()).unwrap();
    setup.does(KeyMove::Keymap(file(), size, 1));
    setup.roundtrip();
    let keyboards = &mut setup.app.keyboards;
    assert!(keyboards.repeats(&keyboard, KEY_A));
    assert!(!keyboards.repeats(&keyboard, KEY_LEFTSHIFT));
    assert!(!keyboards.repeats(&keyboard, u32::MAX));
    assert_eq!(keyboards.len(), 1);
    assert!(!keyboards.is_empty());
}

#[test]
fn leaving_a_surface_is_told_with_it() {
    let mut setup = setup();
    let surface = setup.ready();
    setup.does(KeyMove::Leave);
    setup.roundtrip();
    assert_eq!(setup.app.left, [surface]);
}

#[test]
fn only_so_many_keyboards_are_kept() {
    let mut setup = setup();
    setup.keyboard();
    for _ in 0..MOST_KEYBOARDS + 2 {
        let seat = setup.app.seats.seats().next().unwrap().clone();
        setup.asked.push(seat.get_keyboard(&setup.queue.handle()));
    }
    setup.roundtrip();
    let size = u32::try_from(file().len()).unwrap();
    setup.does(KeyMove::Keymap(file(), size, 1));
    setup.does(KeyMove::Key(KEY_A, true));
    setup.roundtrip();
    assert_eq!(setup.app.pressed.len(), MOST_KEYBOARDS);
    assert_eq!(setup.app.keyboards.len(), MOST_KEYBOARDS);
}

#[test]
fn dropping_a_keyboard_lets_it_go() {
    let mut setup = setup();
    setup.keyboard();
    setup.asked.clear();
    setup.roundtrip();
    let told: Vec<_> = setup.told.try_iter().collect();
    assert!(told.contains(&Told::KeyboardReleased), "{told:?}");
}
