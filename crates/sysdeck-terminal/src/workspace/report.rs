//! Which program is told about the mouse. `Alt` keeps it for sysdeck, to select or move
//! through the history over a program that takes the mouse (`Shift` belongs to the host
//! terminal).

use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};

use super::Workspace;
use crate::pane::Pane;

impl Workspace {
    /// Says whether the event was for a program, and so sysdeck does nothing with it.
    /// A button that went down on a program is its own until it comes up.
    pub fn report_mouse(&mut self, mouse: MouseEvent) -> bool {
        match mouse.kind {
            MouseEventKind::Drag(_) | MouseEventKind::Up(_) => {
                let Some(id) = self.reporting else {
                    return false;
                };
                if let Some(pane) = self.panes.get_mut(&id) {
                    pane.report_mouse(mouse);
                }
                if matches!(mouse.kind, MouseEventKind::Up(_)) {
                    self.reporting = None;
                }
                true
            }
            _ if mouse.modifiers.contains(KeyModifiers::ALT) => false,
            MouseEventKind::Down(_) => self.report_press(mouse),
            _ => self
                .pane_at(mouse.column, mouse.row)
                .and_then(|id| self.panes.get_mut(&id))
                .is_some_and(|pane| pane.report_mouse(mouse)),
        }
    }

    /// As [`Self::report_mouse`] for a button that goes down: the pane takes the focus.
    fn report_press(&mut self, mouse: MouseEvent) -> bool {
        self.reporting = None;
        let Some(id) = self.pane_at(mouse.column, mouse.row) else {
            return false;
        };
        let told = self
            .panes
            .get_mut(&id)
            .is_some_and(|pane| pane.report_mouse(mouse));
        if told {
            self.reporting = Some(id);
            self.dragging = None;
            self.panes.values_mut().for_each(Pane::clear_selection);
            if let Some(tab) = self.tabs.get_mut(self.active) {
                tab.focused = id;
            }
        }
        told
    }
}
