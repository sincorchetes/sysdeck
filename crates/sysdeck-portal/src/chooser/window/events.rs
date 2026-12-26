//! What the compositor says to the window, the keys among it.

use sysdeck_wayland::compositor::CompositorHandler;
use sysdeck_wayland::layer_shell::{Configure, LayerHandler};
use sysdeck_wayland::output::{Output, OutputHandler};
use sysdeck_wayland::reexports::wayland_client::QueueHandle;
use sysdeck_wayland::reexports::wayland_client::protocol::{wl_registry::WlRegistry, wl_surface};
use sysdeck_wayland::registry::Globals;
use sysdeck_wayland::seat::keyboard::{KeyEvent, KeyboardHandler, Keyboards, Keysym, Modifiers};
use sysdeck_wayland::seat::{Capability, Seat, SeatHandler};
use sysdeck_wayland::{
    delegate_compositor, delegate_keyboard, delegate_layer_shell, delegate_output,
    delegate_registry, delegate_seat, delegate_shm,
};

use super::Window;
use crate::chooser::choice::Key;

/// What a key means to the choice, if anything.
fn key_of(keysym: Keysym, text: Option<&str>) -> Option<Key> {
    match keysym {
        Keysym::Up | Keysym::KP_Up | Keysym::k => Some(Key::Up),
        Keysym::Down | Keysym::KP_Down | Keysym::j => Some(Key::Down),
        Keysym::Return | Keysym::KP_Enter => Some(Key::Enter),
        Keysym::Escape => Some(Key::Escape),
        Keysym::space => Some(Key::Space),
        _ => {
            let digit = text?.chars().next()?.to_digit(10)?;
            Some(Key::Number(usize::try_from(digit).ok()?))
        }
    }
}

impl LayerHandler for Window {
    type Tag = ();

    fn configure(&mut self, _: &(), _: Configure) {
        self.configure();
    }

    fn closed(&mut self, _: &()) {
        self.taken_away();
    }
}

impl SeatHandler for Window {
    fn new_capability(&mut self, seat: &Seat, capability: Capability) {
        match capability {
            Capability::Keyboard if !self.keyboard_of.iter().any(|(owner, _)| owner == seat) => {
                self.keyboard_of
                    .push((seat.clone(), seat.get_keyboard(&self.queue)));
            }
            Capability::Pointer if !self.pointer_of.iter().any(|(owner, _)| owner == seat) => {
                self.pointer_of
                    .push((seat.clone(), seat.get_pointer(&self.queue)));
            }
            _ => {}
        }
    }

    fn remove_capability(&mut self, seat: &Seat, capability: Capability) {
        match capability {
            Capability::Keyboard => self.keyboard_of.retain(|(owner, _)| owner != seat),
            Capability::Pointer => self.pointer_of.retain(|(owner, _)| owner != seat),
            Capability::Touch => {}
        }
    }
}

impl KeyboardHandler for Window {
    fn keyboards(&mut self) -> &mut Keyboards {
        &mut self.keyboards
    }

    fn press_key(&mut self, _: &Seat, event: KeyEvent) {
        if let Some(key) = key_of(event.keysym, event.utf8.as_deref()) {
            self.press(key);
        }
    }

    fn release_key(&mut self, _: &Seat, _: KeyEvent) {}

    fn update_modifiers(&mut self, _: &Seat, _: Modifiers) {}
}

impl CompositorHandler for Window {
    fn scale_factor_changed(&mut self, _: &wl_surface::WlSurface, said: i32) {
        self.rescale(said);
    }

    fn frame(&mut self, _: &wl_surface::WlSurface, _: u32) {}
}

impl OutputHandler for Window {
    fn new_output(&mut self, _: &Output) {}
}

impl Globals for Window {
    fn global_added(
        &mut self,
        registry: &WlRegistry,
        name: u32,
        interface: &str,
        version: u32,
        queue: &QueueHandle<Self>,
    ) {
        self.outputs
            .added(registry, name, interface, version, queue);
        self.seats.added(registry, name, interface, version, queue);
    }

    fn global_removed(&mut self, name: u32, _: &QueueHandle<Self>) {
        if self.outputs.removed(name).is_some() {
            self.screen_gone();
        }
        if let Some(seat) = self.seats.removed(name) {
            self.keyboard_of.retain(|(owner, _)| *owner != seat);
            self.pointer_of.retain(|(owner, _)| *owner != seat);
        }
    }
}

delegate_compositor!(Window);
delegate_output!(Window);
delegate_layer_shell!(Window, tag: ());
delegate_seat!(Window);
delegate_keyboard!(Window);
delegate_shm!(Window);
delegate_registry!(Window);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_of_the_choice() {
        assert_eq!(key_of(Keysym::Up, None), Some(Key::Up));
        assert_eq!(key_of(Keysym::k, Some("k")), Some(Key::Up));
        assert_eq!(key_of(Keysym::Down, None), Some(Key::Down));
        assert_eq!(key_of(Keysym::j, Some("j")), Some(Key::Down));
        assert_eq!(key_of(Keysym::Return, Some("\r")), Some(Key::Enter));
        assert_eq!(key_of(Keysym::KP_Enter, None), Some(Key::Enter));
        assert_eq!(key_of(Keysym::Escape, Some("\u{1b}")), Some(Key::Escape));
        assert_eq!(key_of(Keysym::space, Some(" ")), Some(Key::Space));
    }

    #[test]
    fn a_digit_is_a_number_and_anything_else_is_nothing() {
        assert_eq!(key_of(Keysym::_3, Some("3")), Some(Key::Number(3)));
        assert_eq!(key_of(Keysym::_0, Some("0")), Some(Key::Number(0)));
        assert_eq!(key_of(Keysym::a, Some("a")), None);
        assert_eq!(key_of(Keysym::Shift_L, None), None);
        assert_eq!(key_of(Keysym::a, Some("")), None);
    }
}
