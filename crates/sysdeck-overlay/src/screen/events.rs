//! What the compositor says to us, the keys among it.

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

use super::Screen;
use crate::Key;

/// What a key means to the prompt, and the characters it types.
fn keys(keysym: Keysym, text: Option<&str>) -> Vec<Key> {
    match keysym {
        Keysym::Return | Keysym::KP_Enter => vec![Key::Enter],
        Keysym::BackSpace => vec![Key::Backspace],
        Keysym::Escape => vec![Key::Escape],
        Keysym::Up | Keysym::KP_Up => vec![Key::Up],
        Keysym::Down | Keysym::KP_Down => vec![Key::Down],
        Keysym::Tab | Keysym::ISO_Left_Tab => vec![Key::Tab],
        _ => text
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .map(Key::Char)
            .collect(),
    }
}

impl LayerHandler for Screen {
    type Tag = ();

    fn configure(&mut self, _: &(), _: Configure) {
        self.configure();
    }

    // The screen it was on is gone. It is drawn again once the screen is known to be gone.
    fn closed(&mut self, _: &()) {
        self.taken_away();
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
        for key in keys(event.keysym, event.utf8.as_deref()) {
            self.press(key);
        }
    }

    fn release_key(&mut self, _: &Seat, _: KeyEvent) {}

    fn update_modifiers(&mut self, _: &Seat, _: Modifiers) {}
}

impl CompositorHandler for Screen {
    fn scale_factor_changed(&mut self, _: &wl_surface::WlSurface, said: i32) {
        self.rescale(said);
    }

    fn frame(&mut self, _: &wl_surface::WlSurface, _: u32) {}
}

impl OutputHandler for Screen {
    fn new_output(&mut self, _: &Output) {}
}

impl Globals for Screen {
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
        // A question being asked moves to another screen.
        if self.outputs.removed(name).is_some() {
            self.screen_gone();
        }
        if let Some(seat) = self.seats.removed(name) {
            self.keyboard_of.retain(|(owner, _)| *owner != seat);
        }
    }
}

delegate_compositor!(Screen);
delegate_output!(Screen);
delegate_layer_shell!(Screen, tag: ());
delegate_seat!(Screen);
delegate_keyboard!(Screen);
delegate_shm!(Screen);
delegate_registry!(Screen);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_of_the_prompt_and_what_is_typed() {
        assert_eq!(keys(Keysym::Return, Some("\r")), [Key::Enter]);
        assert_eq!(keys(Keysym::KP_Enter, None), [Key::Enter]);
        assert_eq!(keys(Keysym::BackSpace, Some("\u{8}")), [Key::Backspace]);
        assert_eq!(keys(Keysym::Escape, Some("\u{1b}")), [Key::Escape]);
        assert_eq!(keys(Keysym::Up, None), [Key::Up]);
        assert_eq!(keys(Keysym::KP_Up, None), [Key::Up]);
        assert_eq!(keys(Keysym::Down, None), [Key::Down]);
        assert_eq!(keys(Keysym::KP_Down, None), [Key::Down]);
        assert_eq!(keys(Keysym::Tab, Some("\t")), [Key::Tab]);
        assert_eq!(keys(Keysym::ISO_Left_Tab, None), [Key::Tab]);
        assert_eq!(keys(Keysym::a, Some("á")), [Key::Char('á')]);
        assert!(keys(Keysym::Shift_L, None).is_empty());
        assert!(keys(Keysym::c, Some("\u{3}")).is_empty());
    }
}
