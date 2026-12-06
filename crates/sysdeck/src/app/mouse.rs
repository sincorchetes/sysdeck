//! The mouse and the clipboard, which only the panel on screen may ask for.

use crossterm::event::MouseEvent;
use sysdeck_panel::{Focus, Job};

use super::App;

impl App {
    /// Whether the mouse should be captured now: only while the work area has the focus
    /// and the selected panel wants it, and never under the password prompt or the help
    /// modal. Anywhere else the terminal keeps its own selection.
    pub fn wants_mouse(&self) -> bool {
        self.focus == Focus::Work
            && !self.prompt.is_active()
            && !self.help.is_open()
            && !self.nix.is_open()
            && self
                .panels
                .get(self.selected)
                .is_some_and(|p| p.wants_mouse())
    }

    /// What the selected panel asked to copy, if anything, for the host terminal's
    /// clipboard. Only the panel on screen is asked.
    pub fn take_clipboard(&mut self) -> Option<String> {
        if let Some(text) = self.nix.take_copy() {
            return Some(text);
        }
        self.selected_panel_mut()?.take_clipboard()
    }

    /// A mouse event, for the selected panel when the mouse is captured for it.
    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        if !self.wants_mouse() {
            return vec![];
        }
        self.selected_panel_mut()
            .map(|panel| panel.handle_mouse(mouse))
            .unwrap_or_default()
    }
}
