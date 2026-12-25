//! The keys the bar takes: only while the menu of an app of the tray is open, which asks the
//! compositor for the keyboard.

use sysdeck_client_toolkit::reexports::client::protocol::{wl_keyboard, wl_surface};
use sysdeck_client_toolkit::reexports::client::{Connection, QueueHandle};
use sysdeck_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers};

use super::Bar;
use crate::menu::Key;

/// What a key means for the menu, if anything.
fn key_of(keysym: Keysym) -> Option<Key> {
    match keysym {
        Keysym::Up | Keysym::KP_Up => Some(Key::Up),
        Keysym::Down | Keysym::KP_Down => Some(Key::Down),
        Keysym::Left | Keysym::KP_Left => Some(Key::Left),
        Keysym::Right | Keysym::KP_Right => Some(Key::Right),
        Keysym::Return | Keysym::KP_Enter | Keysym::space => Some(Key::Enter),
        Keysym::Escape => Some(Key::Escape),
        _ => None,
    }
}

/// The keys that go on when held down: those that move over the entries. Choosing or closing
/// is done once.
pub fn repeating(keysym: Keysym) -> Option<Key> {
    key_of(keysym).filter(|k| matches!(k, Key::Up | Key::Down | Key::Left | Key::Right))
}

impl KeyboardHandler for Bar {
    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if let Some(key) = key_of(event.keysym) {
            self.menu_key(key);
        }
    }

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
        _: Modifiers,
        _layout: u32,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_of_a_menu_are_the_arrows_enter_space_and_escape() {
        assert_eq!(key_of(Keysym::Down), Some(Key::Down));
        assert_eq!(key_of(Keysym::KP_Up), Some(Key::Up));
        assert_eq!(key_of(Keysym::Return), Some(Key::Enter));
        assert_eq!(key_of(Keysym::space), Some(Key::Enter));
        assert_eq!(key_of(Keysym::Escape), Some(Key::Escape));
        assert_eq!(key_of(Keysym::a), None);
    }

    #[test]
    fn only_the_arrows_go_on_when_held() {
        assert_eq!(repeating(Keysym::Down), Some(Key::Down));
        assert_eq!(repeating(Keysym::Return), None);
        assert_eq!(repeating(Keysym::Escape), None);
    }
}
