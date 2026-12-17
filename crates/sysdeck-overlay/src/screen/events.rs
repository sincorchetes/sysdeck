//! What the compositor says to us, the keys among it.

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

use super::Screen;
use crate::{Content, Key};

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

impl<C: Content> LayerShellHandler for Screen<C> {
    // The screen it was on is gone. It is drawn again once the screen is known to be gone.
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

impl<C: Content> SeatHandler for Screen<C> {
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
            eprintln!("{}: no keyboard: {error}", C::NAMESPACE);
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

impl<C: Content> KeyboardHandler for Screen<C> {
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
        for key in keys(event.keysym, event.utf8.as_deref()) {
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

impl<C: Content> CompositorHandler for Screen<C> {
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

impl<C: Content> OutputHandler for Screen<C> {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    // A question being asked moves to another screen.
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.screen_gone();
    }
}

impl<C: Content> ShmHandler for Screen<C> {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl<C: Content> ProvidesRegistryState for Screen<C> {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(@<C: Content> Screen<C>);
delegate_output!(@<C: Content> Screen<C>);
delegate_layer!(@<C: Content> Screen<C>);
delegate_seat!(@<C: Content> Screen<C>);
delegate_keyboard!(@<C: Content> Screen<C>);
delegate_shm!(@<C: Content> Screen<C>);
delegate_registry!(@<C: Content> Screen<C>);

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
