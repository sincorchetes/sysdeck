//! The boxes over the panel: which one takes the keys, and drawing them.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};

use super::MobilePanel;

impl MobilePanel {
    /// Gives the key to the box that is open, if there is one. Only one is open at a time.
    pub(super) fn answer_open_form(&mut self, code: KeyCode) -> bool {
        if self.profile_form.is_some() {
            self.answer_profile_form(code);
        } else if self.pin_form.is_some() {
            self.answer_pin(code);
        } else {
            return false;
        }
        true
    }

    pub(super) fn draw_forms(&self, frame: &mut Frame, area: Rect) {
        if let Some(form) = &self.profile_form {
            form.draw(frame, area);
        }
        if let Some(form) = &self.pin_form {
            form.draw(frame, area);
        }
    }
}
