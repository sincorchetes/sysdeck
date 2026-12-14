//! The workspaces, one of them shown on each screen: what a compositor talks to.

use std::iter;

use crate::marks::Marks;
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
    /// The screens, in the order they came; there is always one.
    views: Vec<View>,
    /// The screen the keyboard is on.
    focused: usize,
    /// The windows put away, and those that came back from there.
    scratch: Vec<Scratch>,
    marks: Marks,
}

impl Default for Desktop {
    fn default() -> Self {
        Self {
            workspaces: iter::repeat_with(Workspace::default)
                .take(usize::from(WORKSPACES))
                .collect(),
            views: vec![View {
                id: OutputId(0),
                shown: WorkspaceNumber(1),
                mirror_of: None,
            }],
            focused: 0,
            scratch: Vec::new(),
            marks: Marks::default(),
        }
    }
}

impl Desktop {
    /// The workspace shown on the screen with the keyboard.
    pub fn current(&self) -> WorkspaceNumber {
        self.views
            .get(self.focused)
            .map_or(WorkspaceNumber(1), |view| view.shown)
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
        if self.workspaces.iter().any(|w| w.contains(window)) || self.is_put_away(window) {
            return Err(Refused::AlreadyOpen);
        }
        let open: usize = self
            .workspaces
            .iter()
            .map(Workspace::window_count)
            .sum::<usize>()
            .saturating_add(self.put_away_count());
        if open >= MAX_WINDOWS {
            return Err(Refused::TooManyWindows);
        }
        if let Some(workspace) = self.shown_mut() {
            workspace.add_tiled(window);
        }
        Ok(())
    }

    /// Takes a window out of whatever workspace it is in, or out of the scratchpad, with its
    /// marks. False if it is nowhere.
    pub fn close(&mut self, window: WindowId) -> bool {
        self.marks.forget(window);
        let was_put_away = self.forget_scratch(window);
        self.workspaces
            .iter_mut()
            .any(|workspace| workspace.remove(window).is_some())
            || was_put_away
    }

    /// Gives the focus to a window, showing its workspace.
    pub fn focus_window(&mut self, window: WindowId) -> bool {
        let found = (1..=WORKSPACES)
            .map(WorkspaceNumber)
            .zip(&mut self.workspaces)
            .find_map(|(number, workspace)| workspace.focus_window(window).then_some(number));
        if let Some(number) = found {
            self.show(number);
        }
        found.is_some()
    }

    pub fn focus(&mut self, direction: Direction) -> bool {
        self.shown_mut()
            .is_some_and(|workspace| workspace.focus_towards(direction))
    }

    /// Moves the focused window that way; false if it is at the edge of its workspace.
    pub fn move_window(&mut self, direction: Direction) -> Result<bool, Refused> {
        match self.shown_mut() {
            Some(workspace) => workspace.move_towards(direction),
            None => Ok(false),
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

    /// Moves the edge of the focused window on side `edge` by `pixels` (positive is right or
    /// down) in a tree drawn in `area`. False if that side has no neighbor to give or take space.
    pub fn resize_edge(&mut self, edge: Direction, pixels: i32, area: Rect) -> bool {
        self.shown_tiled()
            .is_some_and(|workspace| workspace.tiled.move_edge(edge, pixels, area))
    }

    /// Whether a tiled window of the workspace shown has a neighbor on the other side of its
    /// edge on side `edge`.
    pub fn has_edge(&self, window: WindowId, edge: Direction) -> bool {
        self.shown()
            .is_some_and(|workspace| workspace.tiled.has_edge(window, edge))
    }

    /// The focused window grows towards a direction by `pixels`; at the border of the screen,
    /// where it cannot, the edge opposite shrinks it that way instead.
    pub fn resize_towards(&mut self, direction: Direction, pixels: u32, area: Rect) -> bool {
        let signed = i32::try_from(pixels).unwrap_or(i32::MAX);
        let moved = if direction.is_backwards() {
            signed.saturating_neg()
        } else {
            signed
        };
        self.resize_edge(direction, moved, area)
            || self.resize_edge(direction.opposite(), moved, area)
    }

    /// How the container of the focused window shows its children.
    pub fn set_layout(&mut self, layout: Layout) {
        if let Some(workspace) = self.shown_tiled() {
            workspace.tiled.set_focused_layout(layout);
        }
    }

    /// Shows a workspace: on the screen that has it already, which gets the keyboard, or on
    /// the one that has the keyboard.
    pub fn show(&mut self, number: WorkspaceNumber) {
        let seen = |view: &View| view.shown == number && view.mirror_of.is_none();
        match self.views.iter().position(seen) {
            Some(at) => self.focused = at,
            None => {
                if let Some(view) = self.views.get_mut(self.focused) {
                    view.shown = number;
                }
            }
        }
    }

    /// Sends the focused window to another workspace. The one shown does not change.
    pub fn send_to(&mut self, number: WorkspaceNumber) {
        if let Some(window) = self.focused() {
            self.send_window_to(window, number);
        }
    }

    /// Sends a window, wherever it is, to another workspace: floating if it floated. The one
    /// shown does not change. False if there is no such window.
    pub fn send_window_to(&mut self, window: WindowId, number: WorkspaceNumber) -> bool {
        let Some(from) = self.workspaces.iter().position(|w| w.contains(window)) else {
            return false;
        };
        if from == number.index() {
            return true;
        }
        if self.workspaces.get(number.index()).is_none() {
            return false;
        }
        let floated = self
            .workspaces
            .get_mut(from)
            .and_then(|workspace| workspace.remove(window));
        if let Some(workspace) = self.workspaces.get_mut(number.index()) {
            match floated.flatten() {
                Some(area) => workspace.add_floating(window, area),
                None => workspace.add_tiled(window),
            }
        }
        true
    }

    /// Where the windows and titles seen on the screen with the keyboard go, on an area of
    /// this size, with title bars `bar` high.
    pub fn place(&self, area: Rect, bar: u32) -> Scene {
        self.place_on(self.focused_output(), area, bar)
    }

    fn shown(&self) -> Option<&Workspace> {
        self.workspaces.get(self.current().index())
    }

    /// The workspace shown, when its focus is in the tree.
    fn shown_tiled(&mut self) -> Option<&mut Workspace> {
        self.shown_mut()
            .filter(|workspace| !workspace.floating_has_focus())
    }

    fn shown_mut(&mut self) -> Option<&mut Workspace> {
        let at = self.current().index();
        self.workspaces.get_mut(at)
    }
}

mod floating;
mod fullscreen;
mod marking;
mod outputs;
mod scratchpad;
use outputs::View;
pub use outputs::{MAX_OUTPUTS, OutputId};
use scratchpad::Scratch;
pub use scratchpad::Scratched;

#[cfg(test)]
mod tests;
