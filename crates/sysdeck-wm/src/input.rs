//! What the host window sends: keys are shortcuts or go to the focused client, and the pointer
//! goes to what is under it.

use std::env;
use std::ffi::{OsStr, OsString};

use smithay::backend::input::{
    AbsolutePositionEvent, Axis, ButtonState, Event, InputBackend, InputEvent, InputTime, KeyState,
    KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
};
use smithay::input::keyboard::{FilterResult, Keycode};
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
use smithay::utils::{Logical, Point, SERIAL_COUNTER};

use crate::floating::DragKind;
use crate::keys::{self, Action};
use crate::state::State;

fn side(length: u32) -> i32 {
    i32::try_from(length).unwrap_or(i32::MAX)
}

// The codes of the buttons of a mouse, as the kernel names them.
const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;

impl State {
    pub fn input<B: InputBackend>(&mut self, event: InputEvent<B>) {
        // A device that comes or goes is nobody at the keyboard.
        if !matches!(
            event,
            InputEvent::DeviceAdded { .. } | InputEvent::DeviceRemoved { .. }
        ) {
            self.idle.activity();
        }
        match event {
            InputEvent::Keyboard { event, .. } => self.key::<B>(&event),
            InputEvent::PointerMotionAbsolute { event, .. } => self.motion::<B>(&event),
            InputEvent::PointerMotion { event, .. } => self.moved::<B>(&event),
            InputEvent::PointerButton { event, .. } => self.button::<B>(&event),
            InputEvent::PointerAxis { event, .. } => self.scroll::<B>(&event),
            _ => {}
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
                let action = key
                    .raw_latin_sym_or_raw_current_sym()
                    .and_then(|key| keys::action(&held, key))
                    // Behind the lock every key is for the locker, except to start it again.
                    .filter(|action| !state.lock.is_locked() || *action == Action::Lock);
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

    fn run(&mut self, action: Action) {
        let done = match action {
            Action::Focus(direction) => {
                self.desktop.focus(direction);
                Ok(())
            }
            Action::Move(direction) => self.desktop.move_window(direction),
            Action::Split(axis) => self.desktop.split(axis),
            Action::Layout(layout) => {
                self.desktop.set_layout(layout);
                Ok(())
            }
            Action::Show(number) => {
                self.desktop.show(number);
                Ok(())
            }
            Action::SendTo(number) => {
                self.desktop.send_to(number);
                Ok(())
            }
            Action::Float => {
                self.toggle_floating();
                Ok(())
            }
            Action::FocusMode => {
                self.desktop.toggle_focus();
                Ok(())
            }
            Action::Terminal => {
                self.open_terminal();
                Ok(())
            }
            Action::Launcher => {
                self.toggle_launcher();
                Ok(())
            }
            Action::Lock => {
                self.lock_screen();
                Ok(())
            }
            Action::Close => {
                self.close_focused();
                Ok(())
            }
            Action::Quit => {
                self.stop.stop();
                Ok(())
            }
        };
        if let Err(refused) = done {
            eprintln!("sysdeck-wm: not done: {refused:?}");
        }
        self.arrange();
    }

    /// Asks the focused window to close: the client decides, and may ask the user first.
    fn close_focused(&self) {
        let window = self.desktop.focused().and_then(|id| self.windows.get(&id));
        if let Some(top) = window.and_then(|window| window.toplevel()) {
            top.send_close();
        }
    }

    /// Our own terminal, or the program `SYSDECK_WM_TERMINAL` names.
    fn open_terminal(&self) {
        match env::var_os("SYSDECK_WM_TERMINAL") {
            Some(terminal) => self.start(&terminal, &[]),
            None => self.start(
                OsStr::new("sysdeck-window"),
                &[OsString::from("--terminal")],
            ),
        }
    }

    /// A pointer that says where it is, as the host's does.
    fn motion<B: InputBackend>(&mut self, event: &B::PointerMotionAbsoluteEvent) {
        let Some(area) = self.screen_area() else {
            return;
        };
        let size = (side(area.width), side(area.height));
        let location = event.position_transformed(size.into());
        self.point_at(location, event.time());
    }

    /// A mouse or a touchpad, which say how far they went.
    fn moved<B: InputBackend>(&mut self, event: &B::PointerMotionEvent) {
        let (Some(area), Some(pointer)) = (self.screen_area(), self.seat.get_pointer()) else {
            return;
        };
        let (from, by) = (pointer.current_location(), event.delta());
        // The last pixel of the screen, not the one after it.
        let last = |side: u32| f64::from(side.saturating_sub(1));
        let location = (
            (from.x + by.x).clamp(0.0, last(area.width)),
            (from.y + by.y).clamp(0.0, last(area.height)),
        );
        self.point_at(location.into(), event.time());
    }

    pub fn point_at(&mut self, location: Point<f64, Logical>, time: InputTime) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        self.needs_redraw |= self.bare;
        // While a window is held, no client has the pointer.
        let under = match self.drag {
            Some(_) => None,
            None => self.hit(location).surface,
        };
        let motion = MotionEvent {
            location,
            serial: SERIAL_COUNTER.next_serial(),
            time,
        };
        pointer.motion(self, under, &motion);
        pointer.frame(self);
        self.drag_to(location);
    }

    fn button<B: InputBackend>(&mut self, event: &B::PointerButtonEvent) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        // The buttons of a held window are ours until the one that holds it is let go.
        if let Some(drag) = &self.drag {
            if event.state() == ButtonState::Released && event.button_code() == drag.button {
                self.drag = None;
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

    /// Gives the focus to what is clicked. True if the press took hold of a floating window
    /// and is not for the client.
    fn press(&mut self, button: u32, at: Point<f64, Logical>) -> bool {
        let hit = self.hit(at);
        let Some(id) = hit.window else {
            return false;
        };
        if self.desktop.focused() != Some(id) && self.desktop.focus_window(id) {
            self.arrange();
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
        self.start_drag(id, kind, button, at)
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
mod tests;
