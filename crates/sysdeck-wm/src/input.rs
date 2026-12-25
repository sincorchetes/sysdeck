//! What the host window sends: keys are shortcuts or go to the focused client, and the pointer
//! goes to what is under it.

use sysdeck_compositor::backend::input::{
    AbsolutePositionEvent, Axis, ButtonState, Event, InputBackend, InputEvent, InputTime, KeyState,
    KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
};
use sysdeck_compositor::input::keyboard::{FilterResult, Keycode};
use sysdeck_compositor::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
use sysdeck_compositor::utils::{Logical, Point, Rectangle, SERIAL_COUNTER};

use crate::floating::DragKind;
use crate::keys::{self, Action};
use crate::state::State;
use sysdeck_wm_tree::WindowId;

// The codes of the buttons of a mouse, as the kernel names them.
mod pointer;

const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;

impl State {
    /// A mark that waits for its key is forgotten if a program has every key or the screen is
    /// locked: the key would not be ours.
    fn keep_marking(&mut self, inhibited: bool) {
        if inhibited || self.lock.is_locked() {
            self.marking = None;
        }
    }

    /// The resize mode is ours: a program that has every key ends it, and the keys are its own.
    fn keep_resize_mode(&mut self, inhibited: bool) {
        let was_on = self.tile_resize.mode;
        self.tile_resize.mode = was_on && !inhibited;
        self.needs_redraw |= was_on && !self.tile_resize.mode;
    }

    /// The user did something: they are not idle, the veil goes, and the wait for the frame that
    /// shows it begins.
    pub(crate) fn user_acted(&mut self) {
        self.idle.activity();
        self.lift_veil();
        self.latency.input();
    }

    pub fn input<B: InputBackend>(&mut self, event: InputEvent<B>) {
        // A device that comes or goes is nobody at the keyboard.
        if !matches!(
            event,
            InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. }
        ) {
            self.user_acted();
        }
        match event {
            InputEvent::DeviceAdded { device } => {
                self.touch_device_added(&device);
                self.tablet_added(&device);
            }
            InputEvent::DeviceRemoved { device } => {
                self.touch_device_removed(&device);
                self.tablet_removed(&device);
            }
            InputEvent::Keyboard { event, .. } => self.key::<B>(&event),
            InputEvent::PointerMotionAbsolute { event, .. } => self.motion::<B>(&event),
            InputEvent::PointerMotion { event, .. } => self.moved::<B>(&event),
            InputEvent::PointerButton { event, .. } => self.button::<B>(&event),
            InputEvent::PointerAxis { event, .. } => self.scroll::<B>(&event),
            InputEvent::TouchDown { event } => self.touch_down::<B>(&event),
            InputEvent::TouchMotion { event } => self.touch_motion::<B>(&event),
            InputEvent::TouchUp { event } => self.touch_up::<B>(&event),
            InputEvent::TouchFrame { .. } => self.touch_frame(),
            InputEvent::TouchCancel { .. } => self.touch_cancel(),
            InputEvent::TabletToolProximity { event } => self.tablet_proximity::<B>(&event),
            InputEvent::TabletToolAxis { event } => self.tablet_axis::<B>(&event),
            InputEvent::TabletToolTip { event } => self.tablet_tip::<B>(&event),
            InputEvent::TabletToolButton { event } => self.tablet_button::<B>(&event),
            event => self.gesture::<B>(event),
        }
    }

    fn key<B: InputBackend>(&mut self, event: &B::KeyboardKeyEvent) {
        if let Some(action) = self.shortcut(event.key_code(), event.state(), Event::time(event)) {
            self.run(action);
        }
    }

    /// Takes a key: a shortcut is returned and kept from the client, anything else goes on
    /// to the focused one.
    fn shortcut(&mut self, code: Keycode, key_state: KeyState, time: InputTime) -> Option<Action> {
        let keyboard = self.seat.get_keyboard()?;
        let pressed = key_state == KeyState::Pressed;
        let action = keyboard.input(
            self,
            code,
            key_state,
            SERIAL_COUNTER.next_serial(),
            time,
            |state, modifiers, key| {
                if !pressed {
                    return match state.taken_keys.remove(&code) {
                        true => FilterResult::Intercept(None),
                        false => FilterResult::Forward,
                    };
                }
                if let Some(console) = keys::console(key.modified_sym()) {
                    state.switch_to = Some(console);
                    state.taken_keys.insert(code);
                    return FilterResult::Intercept(None);
                }
                let held = state.as_shortcut(modifiers);
                let symbol = key.raw_latin_sym_or_raw_current_sym();
                // A program that has every key keeps them, but for the keys of the laptop and
                // the one that takes them back.
                let inhibited = state.shortcuts_inhibited();
                if inhibited && symbol.is_some_and(|key| keys::takes_keys_back(&held, key)) {
                    state.take_keys_back();
                    state.taken_keys.insert(code);
                    return FilterResult::Intercept(None);
                }
                state.keep_marking(inhibited);
                if let Some(how) = state.marking
                    && let Some(key) = symbol.filter(|key| !key.is_modifier_key())
                {
                    state.marking = None;
                    state.taken_keys.insert(code);
                    return FilterResult::Intercept(Some(Action::Marked(
                        how,
                        keys::mark_name(key),
                    )));
                }
                state.keep_resize_mode(inhibited);
                if state.tile_resize.mode && !state.lock.is_locked() {
                    // Any key that is not for resizing, and no modifier, ends the mode.
                    if let Some(action) = symbol.and_then(keys::resizing) {
                        state.taken_keys.insert(code);
                        return FilterResult::Intercept(Some(action));
                    }
                    state.tile_resize.mode = symbol.is_some_and(|key| key.is_modifier_key());
                    state.needs_redraw |= !state.tile_resize.mode;
                }
                let touchpad = (code.raw() == keys::TOUCHPAD_CODE).then_some(Action::Touchpad);
                let named = symbol.and_then(|key| {
                    keys::hardware(key).or_else(|| match inhibited {
                        true => None,
                        false => state.shortcut_for(modifiers, &held, key),
                    })
                });
                let action = touchpad
                    .or(named)
                    // Behind the lock every key is for the locker, except to start it again
                    // and those of the volume, the light and what is playing.
                    .filter(|action| {
                        !state.lock.is_locked()
                            || matches!(
                                action,
                                Action::Lock
                                    | Action::Sysdeck(..)
                                    | Action::Touchpad
                                    | Action::PowerButton
                            )
                    });
                match action {
                    Some(action) => {
                        state.taken_keys.insert(code);
                        FilterResult::Intercept(Some(action))
                    }
                    None => FilterResult::Forward,
                }
            },
        );
        action.flatten()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests;
