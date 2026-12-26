//! The keyboard of the lock screen.

use sysdeck_wayland::seat::keyboard::{KeyEvent, KeyboardHandler, Keyboards, Keysym, Modifiers};
use sysdeck_wayland::seat::{Capability, Seat, SeatHandler};
use sysdeck_wayland::{delegate_keyboard, delegate_seat};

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
    fn new_capability(&mut self, seat: &Seat, capability: Capability) {
        if capability == Capability::Keyboard && !self.has_keyboard(seat) {
            self.keyboard_of
                .push((seat.clone(), seat.get_keyboard(&self.queue)));
        }
    }

    fn remove_capability(&mut self, seat: &Seat, capability: Capability) {
        if capability == Capability::Keyboard {
            self.keyboard_of.retain(|(owner, _)| owner != seat);
        }
    }
}

impl KeyboardHandler for Screen {
    fn keyboards(&mut self) -> &mut Keyboards {
        &mut self.keyboards
    }

    fn press_key(&mut self, _: &Seat, event: KeyEvent) {
        let control = self.control;
        if let Some(key) = key(event.keysym, event.utf8.as_deref(), control) {
            self.press(key);
        }
    }

    fn release_key(&mut self, _: &Seat, _: KeyEvent) {}

    fn update_modifiers(&mut self, _: &Seat, modifiers: Modifiers) {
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
