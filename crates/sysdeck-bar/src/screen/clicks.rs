//! What a press of the pointer on the bar does: shows a workspace, or asks an app of the tray.

use sysdeck_client_toolkit::reexports::client::protocol::{wl_output, wl_surface};
use sysdeck_client_toolkit::seat::pointer::{BTN_LEFT, BTN_MIDDLE, BTN_RIGHT};
use sysdeck_client_toolkit::shell::WaylandSurface;
use sysdeck_indicators::State;
use sysdeck_tray::Action;

use super::Bar;
use crate::indicators;
use crate::picture::button_at;
use crate::tray;

impl Bar {
    /// A button went down at `at` of `surface`. The icons of the tray are laid out from the right
    /// edge, so they are found by how far from it the pointer is.
    pub fn pressed(&mut self, surface: &wl_surface::WlSurface, button: u32, at: (f64, f64)) {
        let Some((width, output)) = self
            .strips
            .iter()
            .find(|s| s.layer.wl_surface() == surface)
            .and_then(|s| Some((s.width?, s.output.clone())))
        else {
            return;
        };
        if let Some(icon) = self.painter.icon_at(width, at.0) {
            let left = self.painter.icon_left(width, icon).unwrap_or(0.0);
            let tray = self.tray.shown().count();
            match icon.checked_sub(tray) {
                Some(nth) => self.press_indicator(nth, button, (&output, left)),
                None => self.ask_item(icon, button, at, (&output, left)),
            }
        } else if button == BTN_LEFT {
            self.show_workspace(at.0, &output);
        }
    }

    /// A click on the `nth` indicator: the left button opens its menu, the middle one does its
    /// quick action.
    fn press_indicator(&mut self, nth: usize, button: u32, anchor: (&wl_output::WlOutput, f32)) {
        let Some(state) = self.indicators.nth(nth) else {
            return;
        };
        match (state, button) {
            (State::Power, BTN_LEFT) => {
                indicators::open_power();
            }
            // The player is opened with the left button and its menu is the right one's.
            (State::Player(_), BTN_LEFT) => indicators::open_player(),
            // The panel of the backups is opened with the left button: the bar asks for no copy.
            (State::Backups(_), BTN_LEFT) => {
                indicators::open_backups();
            }
            // The jobs are listed in a box of their own, with the left button.
            (State::Printing(_), BTN_LEFT) => {
                indicators::open_printing_jobs();
            }
            // The history is searched with the left button and its menu is the right one's.
            (State::Clipboard(_), BTN_LEFT) => {
                indicators::open_clipboard_search();
            }
            (State::Player(_), BTN_RIGHT) | (State::Clipboard(_), BTN_RIGHT) | (_, BTN_LEFT) => {
                self.ask_indicator_menu(state.indicator(), anchor.0, anchor.1);
            }
            (_, BTN_MIDDLE) => self.quick_action(state),
            _ => {}
        }
    }

    /// The pointer is a click on an item: its app does what the button means. The menu of one
    /// that has it is drawn by the bar, under its icon, which is `anchor` of `output`; the
    /// others are asked to show their own.
    fn ask_item(
        &mut self,
        icon: usize,
        button: u32,
        at: (f64, f64),
        anchor: (&wl_output::WlOutput, f32),
    ) {
        let Some(item) = self.tray.at(icon) else {
            return;
        };
        let (address, menu) = (item.address.clone(), item.menu.clone());
        match (menu, tray::action_of(button)) {
            (Some(path), Some(Action::ContextMenu)) => {
                self.ask_menu(&address, &path, anchor.0, anchor.1);
            }
            (_, Some(action)) => {
                if let Some(bus) = &self.bus {
                    // Of the strip, which is as far as the bar knows.
                    tray::ask(bus, &address, action, (at.0 as i32, at.1 as i32));
                }
            }
            _ => {}
        }
    }

    /// A click at `x` on the strip of a screen shows the workspace of the button there.
    fn show_workspace(&self, x: f64, output: &wl_output::WlOutput) {
        let (Some(manager), Some(listed)) = (&self.manager, self.workspaces.of(output)) else {
            return;
        };
        let at = button_at(x, listed.shown().count());
        if let Some(workspace) = at.and_then(|at| listed.shown().nth(at)) {
            workspace.key.activate();
            manager.workspace_manager().commit();
        }
    }
}
