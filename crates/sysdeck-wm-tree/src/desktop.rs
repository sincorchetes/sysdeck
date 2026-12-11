//! The workspaces, one of them shown: what a compositor talks to.

use std::iter;

use crate::workspace::Workspace;
use crate::{Axis, Direction, Layout, MAX_WINDOWS, Rect, Refused, Scene, WORKSPACES, WindowId};

/// A workspace, from 1 to [`WORKSPACES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkspaceNumber(u8);

impl WorkspaceNumber {
    pub fn new(number: u8) -> Option<Self> {
        (1..=WORKSPACES).contains(&number).then_some(Self(number))
    }

    pub fn get(self) -> u8 {
        self.0
    }

    fn index(self) -> usize {
        usize::from(self.0.saturating_sub(1))
    }
}

#[derive(Debug)]
pub struct Desktop {
    workspaces: Vec<Workspace>,
    current: WorkspaceNumber,
}

impl Default for Desktop {
    fn default() -> Self {
        Self {
            workspaces: iter::repeat_with(Workspace::default)
                .take(usize::from(WORKSPACES))
                .collect(),
            current: WorkspaceNumber(1),
        }
    }
}

impl Desktop {
    pub fn current(&self) -> WorkspaceNumber {
        self.current
    }

    /// Whether there is any window in a workspace.
    pub fn is_occupied(&self, number: WorkspaceNumber) -> bool {
        self.workspaces
            .get(number.index())
            .is_some_and(|workspace| workspace.window_count() > 0)
    }

    pub fn focused(&self) -> Option<WindowId> {
        self.shown()?.focused_window()
    }

    /// A new window of the workspace shown: it goes after the focused one and takes the focus.
    pub fn open(&mut self, window: WindowId) -> Result<(), Refused> {
        if self.workspaces.iter().any(|w| w.contains(window)) {
            return Err(Refused::AlreadyOpen);
        }
        let open: usize = self.workspaces.iter().map(Workspace::window_count).sum();
        if open >= MAX_WINDOWS {
            return Err(Refused::TooManyWindows);
        }
        if let Some(workspace) = self.shown_mut() {
            workspace.add_tiled(window);
        }
        Ok(())
    }

    /// Takes a window out of whatever workspace it is in. False if it is in none.
    pub fn close(&mut self, window: WindowId) -> bool {
        self.workspaces
            .iter_mut()
            .any(|workspace| workspace.remove(window).is_some())
    }

    /// Gives the focus to a window, showing its workspace.
    pub fn focus_window(&mut self, window: WindowId) -> bool {
        let found = (1..=WORKSPACES)
            .map(WorkspaceNumber)
            .zip(&mut self.workspaces)
            .find_map(|(number, workspace)| workspace.focus_window(window).then_some(number));
        if let Some(number) = found {
            self.current = number;
        }
        found.is_some()
    }

    pub fn focus(&mut self, direction: Direction) -> bool {
        self.shown_mut()
            .is_some_and(|workspace| workspace.focus_towards(direction))
    }

    pub fn move_window(&mut self, direction: Direction) -> Result<(), Refused> {
        match self.shown_mut() {
            Some(workspace) => workspace.move_towards(direction),
            None => Ok(()),
        }
    }

    /// The next window opened beside the focused one goes along this axis, with it, in a
    /// container of their own. Floating windows have no containers.
    pub fn split(&mut self, axis: Axis) -> Result<(), Refused> {
        match self.shown_tiled() {
            Some(workspace) => workspace.tiled.split_focused(axis),
            None => Ok(()),
        }
    }

    /// How the container of the focused window shows its children.
    pub fn set_layout(&mut self, layout: Layout) {
        if let Some(workspace) = self.shown_tiled() {
            workspace.tiled.set_focused_layout(layout);
        }
    }

    pub fn show(&mut self, number: WorkspaceNumber) {
        self.current = number;
    }

    /// Sends the focused window to another workspace. The one shown does not change.
    pub fn send_to(&mut self, number: WorkspaceNumber) {
        let Some(window) = self.focused() else {
            return;
        };
        if number == self.current {
            return;
        }
        let floated = self
            .shown_mut()
            .and_then(|workspace| workspace.remove(window));
        if let Some(workspace) = self.workspaces.get_mut(number.index()) {
            match floated.flatten() {
                Some(area) => workspace.add_floating(window, area),
                None => workspace.add_tiled(window),
            }
        }
    }

    /// Where the windows and titles seen in the workspace shown go, on a screen of this area,
    /// with title bars `bar` high.
    pub fn place(&self, area: Rect, bar: u32) -> Scene {
        let mut scene = Scene::default();
        if let Some(workspace) = self.shown() {
            workspace.place(area, bar, &mut scene);
        }
        scene
    }

    fn shown(&self) -> Option<&Workspace> {
        self.workspaces.get(self.current.index())
    }

    /// The workspace shown, when its focus is in the tree.
    fn shown_tiled(&mut self) -> Option<&mut Workspace> {
        self.shown_mut()
            .filter(|workspace| !workspace.floating_has_focus())
    }

    fn shown_mut(&mut self) -> Option<&mut Workspace> {
        self.workspaces.get_mut(self.current.index())
    }
}

mod floating;
mod fullscreen;

#[cfg(test)]
mod tests;
