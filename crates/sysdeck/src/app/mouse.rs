//! The mouse and the clipboard, which only the panel on screen may ask for.

use crossterm::event::MouseEvent;
use sysdeck_panel::{Focus, Job, PanelView};

use super::App;

impl App {
    /// Whether the mouse should be captured now: only while the work area has the focus
    /// and the selected panel wants it, and never under the password prompt or the help
    /// modal. Anywhere else the terminal keeps its own selection.
    pub fn wants_mouse(&self) -> bool {
        self.panel_in_use().is_some_and(|p| p.wants_mouse())
    }

    /// Whether pasted text should arrive whole now, under the same conditions.
    pub fn wants_paste(&self) -> bool {
        self.panel_in_use().is_some_and(|p| p.takes_paste())
    }

    /// Text pasted on the host terminal, for the panel that asked to take it whole.
    pub fn paste(&mut self, text: &str) {
        if self.wants_paste()
            && let Some(panel) = self.selected_panel_mut()
        {
            panel.paste(text);
        }
    }

    /// The selected panel, while the work area has the focus and nothing is over it.
    fn panel_in_use(&self) -> Option<&dyn PanelView> {
        let covered = self.prompt.is_active() || self.help.is_open() || self.nix.is_open();
        (self.focus == Focus::Work && !covered)
            .then(|| self.panels.get(self.selected))
            .flatten()
            .map(AsRef::as_ref)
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
