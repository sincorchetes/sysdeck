//! What is asked of a [`Desktop`] about its floating windows.

use super::{Desktop, OutputId};
use crate::{Rect, WindowId};

impl Desktop {
    /// Takes a tiled window out of its tree to float at `area`, which includes its title bar.
    /// A width of zero says its size is not known yet. False if the window is nowhere.
    pub fn float(&mut self, window: WindowId, area: Rect) -> bool {
        let Some(workspace) = self.workspaces.iter_mut().find(|w| w.contains(window)) else {
            return false;
        };
        let filling = workspace.fullscreen;
        workspace.remove(window);
        workspace.add_floating(window, area);
        // A program may ask for the whole screen before it is known to be a dialog.
        workspace.fullscreen = filling;
        true
    }

    /// The focused window floats at `area`, or goes back to the tree if it floats.
    pub fn toggle_floating(&mut self, area: Rect) {
        if let Some(workspace) = self.shown_mut() {
            workspace.toggle_floating(area);
        }
    }

    /// Gives the focus to the floating windows, or back to the tiled ones.
    pub fn toggle_focus(&mut self) {
        if let Some(workspace) = self.shown_mut() {
            workspace.toggle_focus();
        }
    }

    /// Where a window floats, in whatever workspace. `None` if it does not float.
    pub fn floating_area(&self, window: WindowId) -> Option<Rect> {
        self.workspaces
            .iter()
            .flat_map(|workspace| &workspace.floating)
            .find(|floating| floating.window == window)
            .map(|floating| floating.area)
    }

    pub fn set_floating_area(&mut self, window: WindowId, area: Rect) {
        let floating = self
            .workspaces
            .iter_mut()
            .flat_map(|workspace| &mut workspace.floating)
            .find(|floating| floating.window == window);
        if let Some(floating) = floating {
            floating.area = area;
        }
    }

    /// Brings back the floating windows whose title bar could no longer be reached, among
    /// those of what this screen shows.
    pub fn keep_within(&mut self, output: OutputId, screen: Rect, bar: u32) {
        let Some(shown) = self.shown_on(output) else {
            return;
        };
        let workspace = self.workspaces.get_mut(shown.index());
        for floating in workspace.into_iter().flat_map(|w| &mut w.floating) {
            if floating.area.width > 0 {
                floating.area = floating.area.kept_within(screen, bar);
            }
        }
    }
}
