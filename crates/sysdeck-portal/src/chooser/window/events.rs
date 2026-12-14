//! What the compositor says to the window, the keys among it.

use smithay_client_toolkit::compositor::CompositorHandler;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::client::protocol::{
    wl_keyboard, wl_output, wl_seat, wl_surface,
};
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::wlr_layer::{
    LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{
    delegate_compositor, delegate_keyboard, delegate_layer, delegate_output, delegate_registry,
    delegate_seat, delegate_shm, registry_handlers,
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

impl LayerShellHandler for Window {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.taken_away();
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        _: LayerSurfaceConfigure,
        _serial: u32,
    ) {
        self.configure();
    }
}

impl SeatHandler for Window {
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
        match capability {
            Capability::Keyboard => {
                if let Err(error) = self.seats.get_keyboard(queue, &seat, None) {
                    eprintln!("xdg-desktop-portal-sysdeck: no keyboard: {error}");
                }
            }
            Capability::Pointer => {
                if let Err(error) = self.seats.get_pointer(queue, &seat) {
                    eprintln!("xdg-desktop-portal-sysdeck: no pointer: {error}");
                }
            }
            _ => {}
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

impl KeyboardHandler for Window {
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
        if let Some(key) = key_of(event.keysym, event.utf8.as_deref()) {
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
        _: Modifiers,
        _layout: u32,
    ) {
    }
}

impl CompositorHandler for Window {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        said: i32,
    ) {
        self.rescale(said);
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for Window {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.screen_gone();
    }
}

impl ShmHandler for Window {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for Window {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(Window);
delegate_output!(Window);
delegate_layer!(Window);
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
