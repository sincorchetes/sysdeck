//! What the host window sends: keys are shortcuts or go to the focused client, and the pointer
//! goes to what is under it.

use smithay::backend::input::{
    AbsolutePositionEvent, Axis, ButtonState, Event, InputBackend, InputEvent, InputTime, KeyState,
    KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
};
use smithay::input::keyboard::{FilterResult, Keycode};
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
use smithay::utils::{Logical, Point, Rectangle, SERIAL_COUNTER};

use crate::floating::DragKind;
use crate::keys::{self, Action};
use crate::state::State;
use sysdeck_wm_tree::WindowId;

// The codes of the buttons of a mouse, as the kernel names them.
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

    pub fn input<B: InputBackend>(&mut self, event: InputEvent<B>) {
        // A device that comes or goes is nobody at the keyboard.
        if !matches!(
            event,
            InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. }
        ) {
            self.idle.activity();
            self.lift_veil();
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
                        false => keys::action(&held, key),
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

    /// A pointer that says where it is, as the host's does: over all the screens together.
    fn motion<B: InputBackend>(&mut self, event: &B::PointerMotionAbsoluteEvent) {
        let areas = self.space.outputs();
        let areas = areas.filter_map(|output| self.space.output_geometry(output));
        let Some(all) = areas.reduce(Rectangle::merge) else {
            return;
        };
        // Places on screens, in logical pixels: this sum cannot overflow.
        #[allow(clippy::arithmetic_side_effects)]
        let location = event.position_transformed(all.size) + all.loc.to_f64();
        if let Some(location) = self.on_screens(location) {
            self.point_at(location, event.time());
        }
    }

    /// A mouse or a touchpad, which say how far they went.
    fn moved<B: InputBackend>(&mut self, event: &B::PointerMotionEvent) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let (from, by) = (pointer.current_location(), event.delta());
        let Some(location) = self.on_screens((from.x + by.x, from.y + by.y).into()) else {
            return;
        };
        let moved = self.moved_by(location, by, event.delta_unaccel(), event.time());
        if let Some(location) = moved {
            self.point_at(location, event.time());
        }
    }

    pub fn point_at(&mut self, location: Point<f64, Logical>, time: InputTime) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        self.needs_redraw |= self.bare;
        self.follow_pointer(pointer.current_location(), location);
        // While a window is held, no client has the pointer.
        let under = match self.drag {
            Some(_) => None,
            None => self.hit(location).pointed(),
        };
        let motion = MotionEvent {
            location,
            serial: SERIAL_COUNTER.next_serial(),
            time,
        };
        pointer.motion(self, under, &motion);
        pointer.frame(self);
        self.activate_constraint();
        self.drag_to(location);
        self.show_edge_cursor(location);
        self.carry_dragged(location);
    }

    fn button<B: InputBackend>(&mut self, event: &B::PointerButtonEvent) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        // The buttons of a held window are ours until the one that holds it is let go.
        if let Some(drag) = &self.drag {
            if event.state() == ButtonState::Released && event.button_code() == drag.button {
                self.end_drag();
            }
            return;
        }
        if event.state() == ButtonState::Pressed
            && !pointer.is_grabbed()
            && self.press(event.button_code(), pointer.current_location())
        {
            return;
        }
        let button = ButtonEvent {
            button: event.button_code(),
            state: event.state(),
            serial: SERIAL_COUNTER.next_serial(),
            time: event.time(),
        };
        pointer.button(self, &button);
        pointer.frame(self);
    }

    /// Gives the focus to what is pressed or touched: the window, or the screen if it is the bar
    /// or the background.
    pub fn focus_hit(&mut self, window: Option<WindowId>, at: Point<f64, Logical>) {
        let Some(id) = window else {
            // On the bar or the background of another screen: the keyboard goes there.
            self.focus_screen_at(at);
            return;
        };
        if self.desktop.focused() != Some(id) && self.desktop.focus_window(id) {
            self.arrange();
        }
    }

    /// Gives the focus to what is clicked. True if the press took hold of a floating window
    /// and is not for the client.
    fn press(&mut self, button: u32, at: Point<f64, Logical>) -> bool {
        if button == LEFT && self.start_edge_drag(button, at) {
            return true;
        }
        let hit = self.hit(at);
        let Some(id) = hit.window else {
            self.focus_hit(None, at);
            return false;
        };
        self.focus_hit(Some(id), at);
        // What fills the screen is not moved nor resized.
        if self.desktop.fullscreen() == Some(id) {
            return false;
        }
        let main = self
            .seat
            .get_keyboard()
            .is_some_and(|keyboard| self.as_shortcut(&keyboard.modifier_state()).alt);
        let kind = match button {
            LEFT if main || hit.on_title => DragKind::Move,
            RIGHT if main => DragKind::Resize,
            _ => return false,
        };
        // A tiled window has no area of its own to resize: its edges are moved instead.
        self.start_drag(id, kind, button, at)
            || (kind == DragKind::Resize && self.start_tile_drag(id, button, at))
    }

    fn scroll<B: InputBackend>(&mut self, event: &B::PointerAxisEvent) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let mut frame = AxisFrame::new(event.time()).source(event.source());
        for axis in [Axis::Horizontal, Axis::Vertical] {
            let steps = event.amount_v120(axis);
            // A wheel gives steps of 120; 15 logical pixels each is the usual.
            let amount = event
                .amount(axis)
                .unwrap_or_else(|| steps.unwrap_or(0.0) / 8.0);
            if amount != 0.0 {
                frame = frame.value(axis, amount);
                if let Some(steps) = steps {
                    frame = frame.v120(axis, steps as i32);
                }
            } else if event.amount(axis) == Some(0.0) {
                frame = frame.stop(axis);
            }
        }
        pointer.axis(self, frame);
        pointer.frame(self);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests;
