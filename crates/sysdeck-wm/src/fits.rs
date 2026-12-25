//! Which fullscreen windows are shown scaled: the ones that are not the size of their screen.
//! Moved from a screen to another, a game keeps the size it chose; it is scaled and centered so
//! that it fills the screen without being deformed (`fitting.rs`).

use sysdeck_compositor::desktop::Window;
use sysdeck_wm_tree::{Placement, WindowId};

use crate::fitting::Fit;
use crate::state::State;
use crate::tiling::tile;

impl State {
    /// How a placed window is shown, if it is fullscreen and not the size of its screen.
    pub fn fit_of(&self, placed: &Placement) -> Option<Fit> {
        if !placed.fullscreen {
            return None;
        }
        let size = self.windows.get(&placed.window)?.geometry().size;
        Fit::new((size.w, size.h), tile(placed.area))
    }

    /// How every window that is shown scaled is shown.
    pub fn fits(&self) -> Vec<(WindowId, Fit)> {
        let scene = self.scene();
        scene
            .windows
            .iter()
            .filter_map(|placed| Some((placed.window, self.fit_of(placed)?)))
            .collect()
    }

    /// How a window is shown, among the `fits` already worked out.
    pub fn fit_for(&self, fits: &[(WindowId, Fit)], window: &Window) -> Option<Fit> {
        let id = self.window_of(window.toplevel()?.wl_surface())?;
        fits.iter().find(|(of, _)| *of == id).map(|(_, fit)| *fit)
    }
}
