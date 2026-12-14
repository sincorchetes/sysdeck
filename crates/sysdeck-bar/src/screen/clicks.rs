//! What a press of the pointer on the bar does: shows a workspace, or asks an app of the tray.

use smithay_client_toolkit::reexports::client::protocol::wl_surface;
use smithay_client_toolkit::seat::pointer::BTN_LEFT;
use smithay_client_toolkit::shell::WaylandSurface;

use super::Bar;
use crate::picture::button_at;
use crate::tray;

impl Bar {
    /// A button went down at `at` of `surface`. The icons of the tray are laid out from the right
    /// edge, so they are found by how far from it the pointer is.
    pub fn pressed(&mut self, surface: &wl_surface::WlSurface, button: u32, at: (f64, f64)) {
        let Some(width) = self
            .strips
            .iter()
            .find(|s| s.layer.wl_surface() == surface)
            .and_then(|s| s.width)
        else {
            return;
        };
        if let Some(icon) = self.painter.icon_at(f64::from(width) - at.0) {
            self.ask_item(icon, button, at);
        } else if button == BTN_LEFT {
            self.show_workspace(at.0);
        }
    }

    /// The pointer is a click on an item: its app does what the button means.
    fn ask_item(&self, icon: usize, button: u32, at: (f64, f64)) {
        if let (Some(bus), Some(item), Some(action)) =
            (&self.bus, self.tray.at(icon), tray::action_of(button))
        {
            // Of the strip, which is as far as the bar knows.
            tray::ask(bus, &item.address, action, (at.0 as i32, at.1 as i32));
        }
    }

    /// A click at `x` shows the workspace of the button there.
    fn show_workspace(&self, x: f64) {
        let Some(manager) = &self.manager else {
            return;
        };
        let at = button_at(x, self.workspaces.shown().count());
        if let Some(workspace) = at.and_then(|at| self.workspaces.shown().nth(at)) {
            workspace.key.activate();
            manager.commit();
        }
    }
}
