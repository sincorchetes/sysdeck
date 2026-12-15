//! Several screens, as i3 has them: each shows one of the workspaces, which are the same ten
//! for all, and one screen has the keyboard. Unplugging a screen loses nothing: its workspace
//! is only no longer shown.

use super::{Desktop, WorkspaceNumber};
use crate::workspace::Workspace;
use crate::{Rect, Scene, WORKSPACES, WindowId};

/// The most screens at once.
pub const MAX_OUTPUTS: usize = 8;

/// A screen, as the compositor numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OutputId(pub u32);

#[derive(Debug)]
pub(super) struct View {
    pub(super) id: OutputId,
    pub(super) shown: WorkspaceNumber,
    /// The screen it shows the same as, if it is a mirror.
    pub(super) mirror_of: Option<OutputId>,
}

impl Desktop {
    /// A screen was connected: it shows the first empty workspace that no other shows. False if
    /// it is known already or there are too many.
    pub fn add_output(&mut self, id: OutputId) -> bool {
        if self.views.len() >= MAX_OUTPUTS || self.view(id).is_some() {
            return false;
        }
        let free = || {
            (1..=WORKSPACES)
                .map(WorkspaceNumber)
                .filter(|n| !self.views.iter().any(|view| view.shown == *n))
        };
        let shown = free()
            .find(|n| !self.is_occupied(*n))
            .or_else(|| free().next());
        let Some(shown) = shown else {
            return false;
        };
        self.views.push(View {
            id,
            shown,
            mirror_of: None,
        });
        true
    }

    /// A screen was unplugged. The last one stays: its windows have to be somewhere.
    pub fn remove_output(&mut self, id: OutputId) -> bool {
        let at = self.views.iter().position(|view| view.id == id);
        let Some(at) = at.filter(|_| self.views.len() > 1) else {
            return false;
        };
        let keyboard = self.focused_output();
        self.views.remove(at);
        for view in self.views.iter_mut().filter(|v| v.mirror_of == Some(id)) {
            view.mirror_of = None;
        }
        // The keyboard stays on its screen, or goes to the first if that one left.
        self.focused = self
            .views
            .iter()
            .position(|view| view.id == keyboard)
            .unwrap_or(0);
        true
    }

    /// Gives the only screen another name: the first monitor takes the place of the one a
    /// desktop starts with.
    pub fn rename_output(&mut self, from: OutputId, to: OutputId) {
        if self.view(to).is_none()
            && let Some(view) = self.views.iter_mut().find(|view| view.id == from)
        {
            view.id = to;
        }
    }

    pub fn focused_output(&self) -> OutputId {
        self.views
            .get(self.focused)
            .map_or(OutputId(0), |view| view.id)
    }

    /// Gives the keyboard to a screen; to the one a mirror shows the same as.
    pub fn focus_output(&mut self, id: OutputId) -> bool {
        let id = self.source_of(id);
        let at = self.views.iter().position(|view| view.id == id);
        if let Some(at) = at {
            self.focused = at;
        }
        at.is_some()
    }

    /// Shows a workspace on a screen (not a mirror). If another screen showed it, the two swap
    /// what they show, so that none is left with nothing. False if the screen is not one.
    pub fn show_on(&mut self, id: OutputId, number: WorkspaceNumber) -> bool {
        let had = self
            .view(id)
            .filter(|view| view.mirror_of.is_none())
            .map(|view| view.shown);
        let Some(had) = had else {
            return false;
        };
        for view in self
            .views
            .iter_mut()
            .filter(|view| view.mirror_of.is_none())
        {
            if view.id == id {
                view.shown = number;
            } else if view.shown == number {
                view.shown = had;
            }
        }
        true
    }

    /// The workspace a screen shows.
    pub fn shown_on(&self, id: OutputId) -> Option<WorkspaceNumber> {
        self.view(self.source_of(id)).map(|view| view.shown)
    }

    /// The screen a window is seen on, if its workspace is shown.
    pub fn output_of(&self, window: WindowId) -> Option<OutputId> {
        let shown_here = |view: &&View| {
            view.mirror_of.is_none()
                && self
                    .workspaces
                    .get(view.shown.index())
                    .is_some_and(|workspace| workspace.contains(window))
        };
        let view = self.views.iter().find(shown_here);
        view.map(|view| view.id)
    }

    /// Sends the focused window to what another screen shows. The keyboard stays.
    pub fn send_to_output(&mut self, id: OutputId) {
        if let Some(number) = self.shown_on(id) {
            self.send_to(number);
        }
    }

    /// Where the windows and titles seen on a screen go.
    pub fn place_on(&self, id: OutputId, area: Rect, bar: u32) -> Scene {
        let mut scene = Scene::default();
        if let Some(workspace) = self.workspace_on(id) {
            let keyboard = self.source_of(id) == self.focused_output();
            workspace.place(area, bar, keyboard, &mut scene);
        }
        scene
    }

    pub(super) fn workspace_on(&self, id: OutputId) -> Option<&Workspace> {
        self.workspaces.get(self.shown_on(id)?.index())
    }

    /// Makes a screen show the same as another, or stop. False if either is not known, they are
    /// the same, or the other is a mirror itself.
    pub fn set_mirror(&mut self, id: OutputId, of: Option<OutputId>) -> bool {
        let valid = of.is_none_or(|of| {
            of != id && self.view(of).is_some_and(|view| view.mirror_of.is_none())
        });
        if !valid || self.view(id).is_none() {
            return false;
        }
        for view in &mut self.views {
            if view.id == id {
                view.mirror_of = of;
            } else if of.is_some() && view.mirror_of == Some(id) {
                view.mirror_of = None;
            }
        }
        // The keyboard is never on a mirror.
        let keyboard = self.focused_output();
        self.focus_output(keyboard);
        true
    }

    /// The screen that is really seen on this one: itself, or the one it mirrors.
    pub fn source_of(&self, id: OutputId) -> OutputId {
        self.view(id).and_then(|view| view.mirror_of).unwrap_or(id)
    }

    fn view(&self, id: OutputId) -> Option<&View> {
        self.views.iter().find(|view| view.id == id)
    }
}
