//! What the compositor says while an area is being chosen.

use sysdeck_wayland::compositor::CompositorHandler;
use sysdeck_wayland::layer_shell::{Configure, LayerHandler};
use sysdeck_wayland::output::{Output, OutputHandler};
use sysdeck_wayland::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use sysdeck_wayland::reexports::protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use sysdeck_wayland::reexports::wayland_client::protocol::{wl_registry::WlRegistry, wl_surface};
use sysdeck_wayland::reexports::wayland_client::{QueueHandle, delegate_noop};
use sysdeck_wayland::registry::Globals;
use sysdeck_wayland::seat::keyboard::{KeyEvent, KeyboardHandler, Keyboards, Keysym, Modifiers};
use sysdeck_wayland::seat::pointer::BTN_LEFT;
use sysdeck_wayland::seat::{
    Capability, PointerEvent, PointerEventKind, PointerHandler, Seat, SeatHandler,
};
use sysdeck_wayland::{
    delegate_compositor, delegate_keyboard, delegate_layer_shell, delegate_output,
    delegate_pointer, delegate_registry, delegate_seat, delegate_shm,
};

use super::Chooser;

impl LayerHandler for Chooser {
    type Tag = ();

    fn configure(&mut self, _: &(), configure: Configure) {
        self.configure(configure.size);
    }

    fn closed(&mut self, _: &()) {
        self.end(false);
    }
}

impl PointerHandler for Chooser {
    fn pointer_frame(&mut self, _: &Seat, events: &[PointerEvent]) {
        for event in events {
            match event.kind {
                PointerEventKind::Press {
                    button: BTN_LEFT, ..
                } => self.press(event.position),
                PointerEventKind::Motion { .. } => self.motion(event.position),
                PointerEventKind::Release {
                    button: BTN_LEFT, ..
                } => self.release(),
                _ => {}
            }
        }
    }
}

impl KeyboardHandler for Chooser {
    fn keyboards(&mut self) -> &mut Keyboards {
        &mut self.keyboards
    }

    fn press_key(&mut self, _: &Seat, event: KeyEvent) {
        match event.keysym {
            Keysym::Escape => self.end(false),
            Keysym::Return | Keysym::KP_Enter => self.end(true),
            _ => {}
        }
    }

    fn release_key(&mut self, _: &Seat, _: KeyEvent) {}

    fn update_modifiers(&mut self, _: &Seat, _: Modifiers) {}
}

impl SeatHandler for Chooser {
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

impl CompositorHandler for Chooser {
    fn scale_factor_changed(&mut self, _: &wl_surface::WlSurface, _: i32) {}

    fn frame(&mut self, _: &wl_surface::WlSurface, _: u32) {
        self.shown();
    }
}

impl OutputHandler for Chooser {
    fn new_output(&mut self, _: &Output) {}
}

impl Globals for Chooser {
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
        self.outputs.removed(name);
        if let Some(seat) = self.seats.removed(name) {
            self.keyboard_of.retain(|(owner, _)| *owner != seat);
            self.pointer_of.retain(|(owner, _)| *owner != seat);
        }
    }
}

delegate_compositor!(Chooser);
delegate_output!(Chooser);
delegate_layer_shell!(Chooser, tag: ());
delegate_seat!(Chooser);
delegate_keyboard!(Chooser);
delegate_pointer!(Chooser);
delegate_shm!(Chooser);
delegate_registry!(Chooser);
// Neither of them says anything.
delegate_noop!(Chooser: ignore WpViewporter);
delegate_noop!(Chooser: ignore WpViewport);
