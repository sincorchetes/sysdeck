//! What the compositor says to the lock screen.

use sysdeck_canvas::scale_of;
use sysdeck_wayland::compositor::CompositorHandler;
use sysdeck_wayland::output::{Output, OutputHandler};
use sysdeck_wayland::reexports::wayland_client::QueueHandle;
use sysdeck_wayland::reexports::wayland_client::protocol::{wl_registry::WlRegistry, wl_surface};
use sysdeck_wayland::registry::Globals;
use sysdeck_wayland::session_lock::{Configure, SessionLockHandler};
use sysdeck_wayland::{
    delegate_compositor, delegate_output, delegate_registry, delegate_session_lock, delegate_shm,
};

use super::{Screen, Tag};

impl SessionLockHandler for Screen {
    type Tag = Tag;

    // The lock itself says whether it is locked: nothing is unlocked before.
    fn locked(&mut self, _: &Tag) {}

    // Refused or taken away: there is nothing we may show.
    fn finished(&mut self, _: &Tag) {
        self.done = Some(false);
    }

    // The size is cut by the library, and the answer to the compositor is already given.
    fn configure(&mut self, tag: &Tag, configure: Configure) {
        let Some(proxy) = tag else {
            return;
        };
        let ours = self
            .covered
            .iter_mut()
            .find(|c| c.output.as_proxy() == proxy);
        if let Some(covered) = ours {
            covered.size = Some(configure.size);
            self.draw_all();
        }
    }
}

impl OutputHandler for Screen {
    // Surfaces are asked for as soon as a monitor is known: the compositor says locked only
    // when it has something to show.
    fn new_output(&mut self, output: &Output) {
        self.cover(output);
    }
}

impl CompositorHandler for Screen {
    fn scale_factor_changed(&mut self, surface: &wl_surface::WlSurface, said: i32) {
        let ours = self
            .covered
            .iter_mut()
            .find(|c| c.surface.wl_surface() == surface);
        if let Some(covered) = ours {
            covered.scale = scale_of(said);
            self.draw_all();
        }
    }

    fn frame(&mut self, _: &wl_surface::WlSurface, _: u32) {}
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
        if let Some(output) = self.outputs.removed(name) {
            self.covered.retain(|c| c.output != output);
        }
        if let Some(seat) = self.seats.removed(name) {
            self.keyboard_of.retain(|(owner, _)| *owner != seat);
        }
    }
}

delegate_compositor!(Screen);
delegate_output!(Screen);
delegate_session_lock!(Screen, tag: Tag);
delegate_shm!(Screen);
delegate_registry!(Screen);
