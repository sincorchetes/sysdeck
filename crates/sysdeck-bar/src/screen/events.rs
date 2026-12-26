//! What the compositor says to the bar.

use sysdeck_canvas::scale_of;
use sysdeck_wayland::compositor::CompositorHandler;
use sysdeck_wayland::layer_shell::{Configure, LayerHandler};
use sysdeck_wayland::output::{Output, OutputHandler};
use sysdeck_wayland::reexports::wayland_client::QueueHandle;
use sysdeck_wayland::reexports::wayland_client::protocol::{wl_registry::WlRegistry, wl_surface};
use sysdeck_wayland::registry::Globals;
use sysdeck_wayland::seat::{
    Capability, PointerEvent, PointerEventKind, PointerHandler, Seat, SeatHandler,
};
use sysdeck_wayland::{
    delegate_compositor, delegate_keyboard, delegate_layer_shell, delegate_output,
    delegate_pointer, delegate_registry, delegate_seat, delegate_shm,
};

use super::{Bar, Part};

impl LayerHandler for Bar {
    type Tag = Part;

    fn closed(&mut self, part: &Part) {
        match part {
            Part::Strip(output) => self.uncover(output),
            Part::Menu => self.close_menu(),
            Part::Tip => self.tip_closed(),
        }
    }

    fn configure(&mut self, part: &Part, configure: Configure) {
        match part {
            Part::Strip(output) => self.resize(output, configure.size.0),
            Part::Menu => self.menu_configured(configure.size),
            Part::Tip => self.tip_configured(),
        }
    }
}

impl SeatHandler for Bar {
    fn new_capability(&mut self, seat: &Seat, capability: Capability) {
        if capability == Capability::Pointer && !self.pointer_of.iter().any(|(s, _)| s == seat) {
            self.pointer_of
                .push((seat.clone(), seat.get_pointer(&self.queue)));
        }
        // Only the menu takes keys, while it is open.
        if capability == Capability::Keyboard && !self.keyboard_of.iter().any(|(s, _)| s == seat) {
            self.keyboard_of
                .push((seat.clone(), seat.get_keyboard(&self.queue)));
        }
    }

    fn remove_capability(&mut self, seat: &Seat, capability: Capability) {
        match capability {
            Capability::Pointer => self.pointer_of.retain(|(owner, _)| owner != seat),
            Capability::Keyboard => {
                self.keyboard_of.retain(|(owner, _)| owner != seat);
                self.repeat.stop(&self.events);
            }
            _ => {}
        }
    }
}

impl PointerHandler for Bar {
    fn pointer_frame(&mut self, _: &Seat, events: &[PointerEvent]) {
        for event in events {
            if self.menu_pointer(&event.surface, &event.kind, event.position) {
                continue;
            }
            match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    self.hover(&event.surface, event.position);
                }
                PointerEventKind::Leave { .. } => self.unhover(),
                PointerEventKind::Press { button, .. } => {
                    self.unhover();
                    self.pressed(&event.surface, button, event.position);
                }
                _ => {}
            }
        }
    }
}

// Each strip has a fixed height.
impl CompositorHandler for Bar {
    fn scale_factor_changed(&mut self, surface: &wl_surface::WlSurface, said: i32) {
        if !self.menu_rescale(surface, scale_of(said)) {
            self.rescale(surface, said);
        }
    }

    fn frame(&mut self, _: &wl_surface::WlSurface, _: u32) {}
}

impl OutputHandler for Bar {
    fn new_output(&mut self, output: &Output) {
        self.cover(output);
    }
}

impl Globals for Bar {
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
        if let Some(output) = self.outputs.removed(name) {
            self.uncover(output.as_proxy());
        }
        if let Some(seat) = self.seats.removed(name) {
            self.pointer_of.retain(|(owner, _)| *owner != seat);
            self.keyboard_of.retain(|(owner, _)| *owner != seat);
        }
    }
}

delegate_compositor!(Bar);
delegate_output!(Bar);
delegate_layer_shell!(Bar, tag: Part);
delegate_seat!(Bar);
delegate_pointer!(Bar);
delegate_keyboard!(Bar);
delegate_shm!(Bar);
delegate_registry!(Bar);
