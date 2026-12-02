//! The boxes over the panel: which one takes the keys, and drawing them.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};

use super::EthernetPanel;
use crate::bond_form_draw;

impl EthernetPanel {
    /// Gives the key to the box that is open, if there is one. Only one is open at a time.
    pub(super) fn answer_open_form(&mut self, code: KeyCode) -> bool {
        if self.bond_form.is_some() {
            self.answer_bond_form(code);
        } else if self.login.is_some() {
            self.answer_login(code);
        } else if self.behavior.form.is_some() {
            self.answer_behavior(code);
        } else if self.editor.is_some() {
            self.answer_editor(code);
        } else {
            return false;
        }
        true
    }

    pub(super) fn draw_forms(&self, frame: &mut Frame, area: Rect) {
        if let Some(form) = &self.bond_form {
            bond_form_draw::draw(form, frame, area);
        }
        if let Some(login) = &self.login {
            login.draw(frame, area);
        }
        if let Some(form) = &self.behavior.form {
            form.draw(frame, area);
        }
        if let Some(editor) = &self.editor {
            editor.draw(frame, area);
        }
    }
}
