//! The keyboard of the lock screen.

use smithay_client_toolkit::reexports::client::protocol::{wl_keyboard, wl_seat, wl_surface};
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::{delegate_keyboard, delegate_seat};

use crate::prompt::Key;
use crate::screen::Screen;

/// What a key means here. With Control only `u` does something: it clears.
fn key(keysym: Keysym, text: Option<&str>, control: bool) -> Option<Key<'_>> {
    match keysym {
        Keysym::Return | Keysym::KP_Enter => Some(Key::Enter),
        Keysym::BackSpace => Some(Key::Erase),
        Keysym::Escape => Some(Key::Clear),
        Keysym::u if control => Some(Key::Clear),
        _ if control => None,
        _ => text.map(Key::Text),
    }
}

impl SeatHandler for Screen {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        queue: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard
            && let Err(error) = self.seats.get_keyboard(queue, &seat, None)
        {
            eprintln!("sysdeck-lock: no keyboard: {error}");
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        _: Capability,
    ) {
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for Screen {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        let control = self.control;
        if let Some(key) = key(event.keysym, event.utf8.as_deref(), control) {
            self.press(key);
        }
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _layout: u32,
    ) {
        self.control = modifiers.ctrl;
    }
}

delegate_seat!(Screen);
delegate_keyboard!(Screen);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_that_do_something() {
        assert_eq!(key(Keysym::Return, Some("\r"), false), Some(Key::Enter));
        assert_eq!(key(Keysym::KP_Enter, None, false), Some(Key::Enter));
        assert_eq!(key(Keysym::BackSpace, None, false), Some(Key::Erase));
        assert_eq!(key(Keysym::Escape, None, false), Some(Key::Clear));
        assert_eq!(key(Keysym::u, Some("\u{15}"), true), Some(Key::Clear));
        assert_eq!(key(Keysym::c, Some("\u{3}"), true), None);
        assert_eq!(key(Keysym::u, Some("u"), false), Some(Key::Text("u")));
        assert_eq!(key(Keysym::Shift_L, None, false), None);
    }
}
