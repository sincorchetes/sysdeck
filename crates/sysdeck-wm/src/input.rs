//! What the host window sends: keys are shortcuts or go to the focused client, and the pointer
//! goes to what is under it.

use std::env;
use std::ffi::OsString;

use smithay::backend::input::{
    AbsolutePositionEvent, Axis, ButtonState, Event, InputBackend, InputEvent, InputTime, KeyState,
    KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
};
use smithay::desktop::WindowSurfaceType;
use smithay::input::keyboard::{FilterResult, Keycode};
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER};

use crate::keys::{self, Action};
use crate::state::State;

impl State {
    pub fn input<B: InputBackend>(&mut self, event: InputEvent<B>) {
        match event {
            InputEvent::Keyboard { event, .. } => self.key::<B>(&event),
            InputEvent::PointerMotionAbsolute { event, .. } => self.motion::<B>(&event),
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
                let action = key
                    .raw_latin_sym_or_raw_current_sym()
                    .and_then(|key| keys::action(modifiers, key));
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
            Action::Terminal => {
                let terminal =
                    env::var_os("SYSDECK_WM_TERMINAL").unwrap_or_else(|| OsString::from("foot"));
                self.start(&terminal, &[]);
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

    fn motion<B: InputBackend>(&mut self, event: &B::PointerMotionAbsoluteEvent) {
        let area = self
            .space
            .outputs()
            .next()
            .and_then(|output| self.space.output_geometry(output));
        let (Some(area), Some(pointer)) = (area, self.seat.get_pointer()) else {
            return;
        };
        let location = event.position_transformed(area.size);
        let under = self.surface_under(location);
        let motion = MotionEvent {
            location,
            serial: SERIAL_COUNTER.next_serial(),
            time: event.time(),
        };
        pointer.motion(self, under, &motion);
        pointer.frame(self);
    }

    /// The surface under a point of the screen, and where that surface starts.
    // Points inside the screen, in logical pixels: these sums cannot overflow.
    #[allow(clippy::arithmetic_side_effects)]
    fn surface_under(
        &self,
        location: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        let (window, origin) = self.space.element_under(location)?;
        let (surface, at) =
            window.surface_under(location - origin.to_f64(), WindowSurfaceType::ALL)?;
        Some((surface, (at + origin).to_f64()))
    }

    fn button<B: InputBackend>(&mut self, event: &B::PointerButtonEvent) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        if event.state() == ButtonState::Pressed && !pointer.is_grabbed() {
            let location = pointer.current_location();
            // A window or its menu is drawn over the titles, so it is asked first.
            let clicked = self
                .space
                .element_under(location)
                .and_then(|(window, _)| window.toplevel())
                .and_then(|top| self.window_of(top.wl_surface()))
                .or_else(|| self.title_at(location));
            if let Some(id) = clicked
                && self.desktop.focused() != Some(id)
                && self.desktop.focus_window(id)
            {
                self.arrange();
            }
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
