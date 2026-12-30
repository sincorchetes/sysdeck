//! What the compositor says to the window: the size, the keyboard, the frame, the globals.

use sysdeck_wayland::compositor::CompositorHandler;
use sysdeck_wayland::reexports::wayland_client::QueueHandle;
use sysdeck_wayland::reexports::wayland_client::protocol::{wl_registry::WlRegistry, wl_surface};
use sysdeck_wayland::registry::Globals;
use sysdeck_wayland::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keyboards, Modifiers, RepeatInfo,
};
use sysdeck_wayland::seat::{Capability, Seat, SeatHandler};
use sysdeck_wayland::xdg_shell::{Configure, ToplevelHandler};
use sysdeck_wayland::{
    delegate_compositor, delegate_keyboard, delegate_registry, delegate_seat, delegate_shm,
    delegate_xdg_shell,
};

use crate::app::App;
use crate::keys;

impl ToplevelHandler for App {
    type Tag = ();

    fn configure(&mut self, (): &(), configure: Configure) {
        self.configured(configure.size);
    }

    fn closed(&mut self, (): &()) {
        self.stop();
    }
}

impl CompositorHandler for App {
    // The text keeps its size on an output of another scale, for now.
    fn scale_factor_changed(&mut self, _: &wl_surface::WlSurface, _: i32) {}

    fn frame(&mut self, _: &wl_surface::WlSurface, _: u32) {
        self.frame_pending = false;
    }
}

impl SeatHandler for App {
    fn new_capability(&mut self, seat: &Seat, capability: Capability) {
        if capability == Capability::Keyboard && !self.keyboard_of.iter().any(|(s, _)| s == seat) {
            self.keyboard_of
                .push((seat.clone(), seat.get_keyboard(&self.queue)));
        }
    }

    fn remove_capability(&mut self, seat: &Seat, capability: Capability) {
        if capability == Capability::Keyboard {
            self.keyboard_of.retain(|(owner, _)| owner != seat);
            self.repeat.stop(&self.events);
        }
    }
}

impl KeyboardHandler for App {
    fn keyboards(&mut self) -> &mut Keyboards {
        &mut self.keyboards
    }

    fn enter(&mut self, _: &Seat, _: &wl_surface::WlSurface) {
        self.focused = true;
        self.blink_on = true;
        self.dirty = true;
    }

    fn leave(&mut self, _: &Seat, _: &wl_surface::WlSurface) {
        self.focused = false;
        // What was held is not known once the keyboard is gone: the next `modifiers` says it.
        self.modifiers = Default::default();
        self.repeat.stop(&self.events);
        self.dirty = true;
    }

    fn press_key(&mut self, seat: &Seat, event: KeyEvent) {
        // A key that is typed shows the cursor.
        self.blink_on = true;
        let application = self.screen.screen().application_cursor();
        let text = event.utf8.as_deref();
        let Some(bytes) = keys::bytes(event.keysym, text, self.modifiers, application) else {
            return;
        };
        self.send(&bytes);
        let keyboard = self.keyboard_of.iter().find(|(owner, _)| owner == seat);
        let repeats = keyboard.is_some_and(|(_, keyboard)| {
            self.keyboards.repeats(keyboard.as_proxy(), event.raw_code)
        });
        if repeats {
            self.repeat.start(&self.events, event.raw_code, bytes);
        }
        self.dirty = true;
    }

    fn release_key(&mut self, _: &Seat, event: KeyEvent) {
        self.repeat.released(&self.events, event.raw_code);
    }

    fn update_modifiers(&mut self, _: &Seat, modifiers: Modifiers) {
        self.modifiers = modifiers;
    }

    fn repeat_info(&mut self, _: &Seat, info: RepeatInfo) {
        self.repeat.told(info);
    }
}

impl Globals for App {
    fn global_added(
        &mut self,
        registry: &WlRegistry,
        name: u32,
        interface: &str,
        version: u32,
        queue: &QueueHandle<Self>,
    ) {
        self.seats.added(registry, name, interface, version, queue);
    }

    fn global_removed(&mut self, name: u32, _: &QueueHandle<Self>) {
        if let Some(seat) = self.seats.removed(name) {
            self.keyboard_of.retain(|(owner, _)| *owner != seat);
            self.repeat.stop(&self.events);
        }
    }
}

delegate_compositor!(App);
delegate_xdg_shell!(App, tag: ());
delegate_seat!(App);
delegate_keyboard!(App);
delegate_shm!(App);
delegate_registry!(App);
