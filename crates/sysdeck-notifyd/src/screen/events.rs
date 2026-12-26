//! What the compositor says to us.

use sysdeck_wayland::compositor::CompositorHandler;
use sysdeck_wayland::layer_shell::{Configure, LayerHandler};
use sysdeck_wayland::output::{Output, OutputHandler};
use sysdeck_wayland::reexports::wayland_client::QueueHandle;
use sysdeck_wayland::reexports::wayland_client::protocol::{wl_registry::WlRegistry, wl_surface};
use sysdeck_wayland::registry::Globals;
use sysdeck_wayland::seat::pointer::{BTN_LEFT, BTN_RIGHT};
use sysdeck_wayland::seat::{
    Capability, PointerEvent, PointerEventKind, PointerHandler, Seat, SeatHandler,
};
use sysdeck_wayland::{
    delegate_compositor, delegate_layer_shell, delegate_output, delegate_pointer,
    delegate_registry, delegate_seat, delegate_shm,
};

use super::{Place, Screen};

impl LayerHandler for Screen {
    type Tag = Place;

    fn configure(&mut self, place: &Place, _: Configure) {
        self.configured(*place);
    }

    // The screen it was on is gone. It is drawn again once the screen is known to be gone.
    fn closed(&mut self, place: &Place) {
        self.taken_away(*place);
    }
}

impl SeatHandler for Screen {
    fn new_capability(&mut self, seat: &Seat, capability: Capability) {
        if capability == Capability::Pointer && !self.has_pointer(seat) {
            self.pointers
                .push((seat.clone(), seat.get_pointer(&self.queue)));
        }
    }

    fn remove_capability(&mut self, seat: &Seat, capability: Capability) {
        if capability == Capability::Pointer {
            self.pointers.retain(|(owner, _)| owner != seat);
        }
    }
}

impl PointerHandler for Screen {
    fn pointer_frame(&mut self, seat: &Seat, events: &[PointerEvent]) {
        for event in events {
            // The left button takes the user to the program; the right one only sends it away.
            if let PointerEventKind::Press { button, serial, .. } = event.kind
                && matches!(button, BTN_LEFT | BTN_RIGHT)
            {
                let go_to_program = button == BTN_LEFT;
                self.click(
                    seat,
                    &event.surface,
                    event.position.1,
                    serial,
                    go_to_program,
                );
            }
        }
    }
}

// The surfaces have sizes of our choosing.
impl CompositorHandler for Screen {
    fn scale_factor_changed(&mut self, surface: &wl_surface::WlSurface, said: i32) {
        self.rescale(surface, said);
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
        // What was on a screen that went moves to another screen.
        if self.outputs.removed(name).is_some() {
            self.screen_gone();
        }
        if let Some(seat) = self.seats.removed(name) {
            self.pointers.retain(|(owner, _)| *owner != seat);
        }
    }
}

delegate_compositor!(Screen);
delegate_output!(Screen);
delegate_layer_shell!(Screen, tag: Place);
delegate_seat!(Screen);
delegate_pointer!(Screen);
delegate_shm!(Screen);
delegate_registry!(Screen);
