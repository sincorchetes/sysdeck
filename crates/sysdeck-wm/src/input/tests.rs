//! Keys pressed by their codes against the compositor's own keyboard, as the host sends them.

use sysdeck_compositor::backend::input::InputTime;
use sysdeck_compositor::reexports::calloop::EventLoop;
use sysdeck_compositor::reexports::wayland_server::Display;
use sysdeck_wm_tree::{Direction, Rect};

use super::*;
use crate::app::App;
use crate::floating::DragKind;
use crate::marking::Marking;
use crate::sync::ExplicitSync;

// Codes of the evdev keymap.
const ALT: u32 = 64;
const SHIFT: u32 = 50;
const Q: u32 = 24;
const E: u32 = 26;
const LEFT: u32 = 113;
const SPACE: u32 = 65;
const X: u32 = 53;

pub(crate) fn compositor() -> State {
    let events: EventLoop<'static, App> = EventLoop::try_new().unwrap();
    let display: Display<State> = Display::new().unwrap();
    let sync = ExplicitSync::new(events.handle());
    State::new(
        &display.handle(),
        events.get_signal(),
        "unused".into(),
        sync,
        events.handle(),
    )
    .unwrap()
}

/// What the last of these keys does when each is pressed while the ones before stay held.
fn chord(codes: &[u32]) -> Option<Action> {
    chord_on(&mut compositor(), codes)
}

fn chord_on(state: &mut State, codes: &[u32]) -> Option<Action> {
    codes
        .iter()
        .map(|&code| state.shortcut(code.into(), KeyState::Pressed, InputTime::from_millis(0)))
        .last()
        .flatten()
}

/// A laptop sends `KEY_MICMUTE` or `F20` for it, by the codes of the kernel plus eight.
#[test]
fn the_microphone_key_is_known_however_the_laptop_sends_it() {
    let muted = Some(Action::Sysdeck("--volume", "mic-mute"));
    assert_eq!(chord(&[248 + 8]), muted);
    assert_eq!(chord(&[190 + 8]), muted);
}

/// The keys of an ASUS Vivobook: `F14` for its microphone with waves, and the touchpad.
#[test]
fn the_noise_and_touchpad_keys_of_the_laptop_are_known() {
    assert_eq!(
        chord(&[184 + 8]),
        Some(Action::Sysdeck("--volume", "noise-cancel"))
    );
    assert_eq!(chord(&[530 + 8]), Some(Action::Touchpad));
}

#[test]
fn shift_with_an_arrow_moves() {
    assert_eq!(
        chord(&[ALT, SHIFT, LEFT]),
        Some(Action::Move(Direction::Left))
    );
}

#[test]
fn shift_with_a_letter_closes_and_quits() {
    assert_eq!(chord(&[ALT, SHIFT, Q]), Some(Action::Close));
    assert_eq!(chord(&[ALT, SHIFT, E]), Some(Action::Quit));
    assert_eq!(chord(&[SHIFT, ALT, Q]), Some(Action::Close));
}

#[test]
fn shift_with_space_makes_a_window_float() {
    assert_eq!(chord(&[ALT, SHIFT, SPACE]), Some(Action::Float));
}

#[test]
fn a_held_floating_window_follows_the_pointer() {
    let mut state = compositor();
    let window = state.new_window_id();
    state.desktop.open(window).unwrap();
    let area = Rect {
        x: 100,
        y: 50,
        width: 200,
        height: 100,
    };
    assert!(!state.start_drag(window, DragKind::Move, 0x110, (0.0, 0.0).into()));
    state.desktop.float(window, area);
    assert!(state.start_drag(window, DragKind::Move, 0x110, (10.0, 10.0).into()));
    state.drag_to((40.0, 0.0).into());
    let moved = Rect {
        x: 130,
        y: 40,
        ..area
    };
    assert_eq!(state.desktop.floating_area(window), Some(moved));
}

#[test]
fn behind_the_lock_no_shortcut_works_but_the_one_that_locks() {
    let mut state = compositor();
    state.lock_now();
    assert_eq!(chord_on(&mut state, &[ALT, SHIFT, Q]), None);
    assert_eq!(chord_on(&mut state, &[ALT, SHIFT, E]), None);
    assert_eq!(chord_on(&mut state, &[ALT, SHIFT, X]), Some(Action::Lock));
}

#[test]
fn on_the_bare_screen_super_does_what_alt_did() {
    const SUPER: u32 = 133;
    let mut state = compositor();
    state.on_bare_screen();
    assert_eq!(chord_on(&mut state, &[ALT, SHIFT, Q]), None);
    let mut state = compositor();
    state.on_bare_screen();
    assert_eq!(
        chord_on(&mut state, &[SUPER, SHIFT, Q]),
        Some(Action::Close)
    );
}

#[test]
fn the_size_waiting_in_a_drag_is_not_given_to_another_window() {
    let mut state = compositor();
    let (held, other) = (state.new_window_id(), state.new_window_id());
    state.desktop.open(held).unwrap();
    let area = Rect {
        x: 100,
        y: 50,
        width: 200,
        height: 100,
    };
    state.desktop.float(held, area);
    assert!(state.start_drag(held, DragKind::Resize, 0x111, (0.0, 0.0).into()));
    state.drag.as_mut().unwrap().wanted = Some((300, 200).into());
    state.ask_wanted(other);
    assert!(state.drag.as_ref().unwrap().wanted.is_some());
    state.ask_wanted(held);
    assert!(state.drag.as_ref().unwrap().wanted.is_none());
}

/// `KEY_ESC` of the kernel plus eight.
const ESCAPE: u32 = 1 + 8;

#[test]
fn escape_with_the_main_modifier_is_the_programs_when_no_program_has_every_key() {
    let mut state = compositor();
    assert_eq!(chord_on(&mut state, &[ALT, ESCAPE]), None);
    // Nothing was taken from the program: the key goes on to it and its release too.
    assert!(state.taken_keys.is_empty());
}

#[test]
fn the_resize_mode_goes_on_unless_a_program_has_every_key() {
    let mut state = compositor();
    state.tile_resize.mode = true;
    state.needs_redraw = false;
    state.keep_resize_mode(false);
    assert!(state.tile_resize.mode);
    assert!(!state.needs_redraw);
    // A program that has every key ends it, and the border that told of it is drawn again.
    state.keep_resize_mode(true);
    assert!(!state.tile_resize.mode);
    assert!(state.needs_redraw);
}

#[test]
fn a_mode_that_was_not_on_is_not_started_nor_drawn_again() {
    let mut state = compositor();
    state.needs_redraw = false;
    state.keep_resize_mode(true);
    state.keep_resize_mode(false);
    assert!(!state.tile_resize.mode);
    assert!(!state.needs_redraw);
}

const M: u32 = 58;
const A: u32 = 38;

#[test]
fn the_mark_shortcut_is_taken_from_the_keyboard() {
    assert_eq!(chord(&[ALT, M]), Some(Action::Mark(Marking::Set)));
}

#[test]
fn the_key_after_the_shortcut_names_the_mark_with_nothing_held() {
    let mut state = compositor();
    state.marking = Some(Marking::Set);
    assert_eq!(
        chord_on(&mut state, &[A]),
        Some(Action::Marked(Marking::Set, Some('a')))
    );
    assert_eq!(state.marking, None);
    // The key was ours: its release is not for a program.
    assert!(state.taken_keys.contains(&A.into()));
}

#[test]
fn a_key_that_cannot_name_a_mark_ends_the_wait() {
    let mut state = compositor();
    state.marking = Some(Marking::Jump);
    assert_eq!(
        chord_on(&mut state, &[ESCAPE]),
        Some(Action::Marked(Marking::Jump, None))
    );
    assert_eq!(state.marking, None);
}

#[test]
fn a_modifier_does_not_end_the_wait() {
    let mut state = compositor();
    state.marking = Some(Marking::Set);
    assert_eq!(chord_on(&mut state, &[SHIFT]), None);
    assert_eq!(state.marking, Some(Marking::Set));
}

#[test]
fn a_program_that_has_every_key_ends_the_wait() {
    let mut state = compositor();
    state.marking = Some(Marking::Set);
    state.keep_marking(true);
    assert_eq!(state.marking, None);
}

#[test]
fn what_the_user_does_starts_the_wait_that_the_next_frame_ends() {
    let mut state = compositor();
    assert!(!state.latency.has_input_waiting());
    state.user_acted();
    assert!(state.latency.has_input_waiting());
}
