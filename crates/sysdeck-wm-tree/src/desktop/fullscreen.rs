//! What is asked of a [`Desktop`] about the window that fills the screen. Each workspace may
//! have one. It fills the screen while it has the focus, with the floating windows still over
//! it (its dialogs); with the focus on another tiled window the tree is seen again.

use super::{Desktop, OutputId};
use crate::{Placement, Rect, Scene, WindowId};

impl Desktop {
    /// The focused window fills the screen, or stops doing so.
    pub fn toggle_fullscreen(&mut self) {
        let Some(window) = self.focused() else {
            return;
        };
        let filling = self.fullscreen() == Some(window);
        self.set_fullscreen(window, !filling);
    }

    /// What a program asks for its own window, in whatever workspace it is.
    pub fn set_fullscreen(&mut self, window: WindowId, wanted: bool) {
        let Some(workspace) = self.workspaces.iter_mut().find(|w| w.contains(window)) else {
            return;
        };
        if wanted {
            workspace.fullscreen = Some(window);
        } else if workspace.fullscreen == Some(window) {
            workspace.fullscreen = None;
        }
    }

    /// Whether a window is to fill the screen when its turn comes.
    pub fn wants_fullscreen(&self, window: WindowId) -> bool {
        self.workspaces
            .iter()
            .any(|workspace| workspace.fullscreen == Some(window))
    }

    /// The window that fills the screen now.
    pub fn fullscreen(&self) -> Option<WindowId> {
        self.shown()?.filling()
    }

    /// The window that fills this screen now.
    pub fn fullscreen_on(&self, output: OutputId) -> Option<WindowId> {
        self.workspace_on(output)?.filling()
    }

    /// What is seen when a window fills the whole `screen` with the keyboard: it, and the
    /// floating windows over it. `None` when none does.
    pub fn place_fullscreen(&self, screen: Rect, bar: u32) -> Option<Scene> {
        self.place_fullscreen_on(self.focused_output(), screen, bar)
    }

    /// The same for any screen.
    pub fn place_fullscreen_on(&self, output: OutputId, screen: Rect, bar: u32) -> Option<Scene> {
        let window = self.fullscreen_on(output)?;
        let mut scene = self.place_on(output, screen, bar);
        scene.titles.retain(|t| t.floating && t.window != window);
        let focused = self.focused() == Some(window);
        scene.windows.retain(|p| p.floating && p.window != window);
        scene.windows.insert(
            0,
            Placement {
                window,
                area: screen,
                focused,
                floating: false,
                fullscreen: true,
            },
        );
        Some(scene)
    }
}
