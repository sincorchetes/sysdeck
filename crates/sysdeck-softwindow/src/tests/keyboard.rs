//! What the keys of the keyboard write to the program.

use sysdeck_wayland::testing::output::{Command, KeyMove};

use super::world::{KEY_A, KEY_ENTER, KEY_UP, World};

fn typing() -> World {
    let mut world = World::new();
    world.settle();
    world.configure((800, 400));
    world.settle();
    world.give_a_keyboard();
    world
}

#[test]
fn a_key_writes_what_the_layout_makes_of_it() {
    let mut world = typing();
    world.press(KEY_A);
    world.release(KEY_A);
    world.press(KEY_ENTER);
    world.release(KEY_ENTER);
    assert_eq!(world.written(), b"a\r");
}

#[test]
fn a_key_held_with_control_writes_the_control_character() {
    let mut world = typing();
    // The depressed modifiers: the bit of Control.
    world
        .control
        .send(Command::Keyboard(KeyMove::Modifiers(4, 0, 0, 0)));
    world.settle();
    world.press(KEY_A);
    assert_eq!(world.written(), [1]);
}

#[test]
fn a_key_that_is_held_goes_on_at_the_rate_and_stops_when_it_is_released() {
    let mut world = typing();
    world
        .control
        .send(Command::Keyboard(KeyMove::Repeat(100, 20)));
    world.settle();
    world.press(KEY_A);
    world.until(|world| world.written().len() >= 4);
    assert!(world.client.app.repeat.holds());
    world.release(KEY_A);
    assert!(!world.client.app.repeat.holds());
    let so_far = world.written().len();
    world.settle();
    assert_eq!(world.written().len(), so_far);
    assert!(world.written().iter().all(|byte| *byte == b'a'));
}

#[test]
fn with_no_repetition_said_a_key_is_written_once() {
    let mut world = typing();
    world
        .control
        .send(Command::Keyboard(KeyMove::Repeat(0, 20)));
    world.settle();
    world.press(KEY_A);
    world.settle();
    assert_eq!(world.written(), b"a");
    assert!(!world.client.app.repeat.holds());
}

#[test]
fn the_keyboard_going_to_another_window_stops_a_key_that_was_held() {
    let mut world = typing();
    world
        .control
        .send(Command::Keyboard(KeyMove::Repeat(100, 20)));
    world.settle();
    world.press(KEY_A);
    assert!(world.client.app.repeat.holds());
    world.control.send(Command::Keyboard(KeyMove::Leave));
    world.settle();
    assert!(!world.client.app.repeat.holds());
    assert!(!world.client.app.focused);
}

#[test]
fn a_seat_that_goes_takes_its_keyboard_with_it() {
    let mut world = typing();
    assert_eq!(world.client.app.keyboard_of.len(), 1);
    world.control.send(Command::SeatsCan(0));
    world.settle();
    assert!(world.client.app.keyboard_of.is_empty());
}

#[test]
fn a_seat_that_is_removed_takes_its_keyboard_and_a_key_that_was_held_with_it() {
    let mut world = typing();
    world
        .control
        .send(Command::Keyboard(KeyMove::Repeat(100, 20)));
    world.settle();
    world.press(KEY_A);
    assert!(world.client.app.repeat.holds());
    world.control.send(Command::RemoveSeat(0));
    world.settle();
    assert!(world.client.app.keyboard_of.is_empty());
    assert!(!world.client.app.repeat.holds());
}

#[test]
fn a_key_that_is_not_text_goes_with_the_modifiers_that_are_held() {
    let mut world = typing();
    world.press(KEY_UP);
    world.release(KEY_UP);
    assert_eq!(world.written(), b"\x1b[A");
    world
        .control
        .send(Command::Keyboard(KeyMove::Modifiers(4, 0, 0, 0)));
    world.settle();
    world.press(KEY_UP);
    assert_eq!(world.written(), b"\x1b[A\x1b[1;5A");
}

#[test]
fn a_seat_that_has_no_keyboard_is_not_asked_for_one() {
    let mut world = World::new();
    world.settle();
    // A pointer only: bit 1.
    world.control.send(Command::SeatsCan(1));
    world.settle();
    assert!(world.client.app.keyboard_of.is_empty());
}

#[test]
fn the_keyboard_of_a_seat_is_asked_for_once_however_often_it_is_said() {
    let mut world = World::new();
    world.settle();
    for bits in [2, 3, 2, 3] {
        world.control.send(Command::SeatsCan(bits));
        world.settle();
    }
    assert_eq!(world.client.app.keyboard_of.len(), 1);
}

#[test]
fn a_seat_that_comes_later_is_taken_and_its_keyboard_asked_for() {
    let mut world = World::new();
    world.settle();
    assert_eq!(world.client.app.seats.seats().count(), 1);
    world.control.send(Command::AddSeat(7));
    world.control.send(Command::SeatsCan(2));
    world.settle();
    assert_eq!(world.client.app.seats.seats().count(), 2);
    assert_eq!(world.client.app.keyboard_of.len(), 2);
}
