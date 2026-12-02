//! The boxes over the panel: which one takes the keys, and drawing them.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};

use super::VirtualPanel;

impl VirtualPanel {
    /// Gives the key to the box that is open, if there is one. Only one is open at a time.
    pub(super) fn answer_open_form(&mut self, code: KeyCode) -> bool {
        if self.maker.is_some() {
            self.answer_maker(code);
        } else if self.editor.is_some() {
            self.answer_editor(code);
        } else {
            return false;
        }
        true
    }

    pub(super) fn draw_forms(&self, frame: &mut Frame, area: Rect) {
        if let Some(maker) = &self.maker {
            maker.form().draw(frame, area);
        }
        if let Some(editor) = &self.editor {
            editor.draw(frame, area);
        }
    }
}
