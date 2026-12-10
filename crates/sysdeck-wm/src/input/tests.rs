//! Keys pressed by their codes against the compositor's own keyboard, as the host sends them.

use smithay::backend::input::InputTime;
use smithay::reexports::calloop::EventLoop;
use smithay::reexports::wayland_server::Display;
use sysdeck_wm_tree::Direction;

use super::*;
use crate::app::App;
use crate::sync::ExplicitSync;

// Codes of the evdev keymap.
const ALT: u32 = 64;
const SHIFT: u32 = 50;
const Q: u32 = 24;
const E: u32 = 26;
const LEFT: u32 = 113;

fn compositor() -> State {
    let events: EventLoop<'static, App> = EventLoop::try_new().unwrap();
    let display: Display<State> = Display::new().unwrap();
    let sync = ExplicitSync::new(events.handle());
    State::new(
        &display.handle(),
        events.get_signal(),
        "unused".into(),
        sync,
    )
    .unwrap()
}

/// What the last of these keys does when each is pressed while the ones before stay held.
fn chord(codes: &[u32]) -> Option<Action> {
    let mut state = compositor();
    codes
        .iter()
        .map(|&code| state.shortcut(code.into(), KeyState::Pressed, InputTime::from_millis(0)))
        .last()
        .flatten()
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
