//! The boxes over the panel: which one takes the keys, and drawing them.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};

use super::WifiPanel;
use crate::{hidden_draw, hotspot_draw, login_draw, prompt_draw, settings_draw};

impl WifiPanel {
    /// Gives the key to the box that is open, if there is one. Only one is open at a time.
    pub(super) fn answer_open_form(&mut self, code: KeyCode) -> bool {
        if self.secret.is_some() {
            self.answer_secret(code);
        } else if self.editor.is_some() {
            self.answer_editor(code);
        } else if self.prompt.is_some() {
            self.answer_prompt(code);
        } else if self.behavior.form.is_some() {
            self.answer_behavior(code);
        } else if self.login.is_some() {
            self.answer_login(code);
        } else if self.hidden.is_some() {
            self.answer_hidden(code);
        } else if self.hotspot_form.is_some() {
            self.answer_hotspot(code);
        } else {
            return false;
        }
        true
    }

    pub(super) fn draw_forms(&self, frame: &mut Frame, area: Rect) {
        if let Some(form) = &self.editor {
            form.draw(frame, area);
        }
        if let Some(prompt) = &self.prompt {
            prompt_draw::draw(prompt, frame, area);
        }
        if let Some(form) = &self.behavior.form {
            settings_draw::draw(form, frame, area);
        }
        if let Some(form) = &self.login {
            login_draw::draw(form, frame, area);
        }
        if let Some(form) = &self.hidden {
            hidden_draw::draw(form, frame, area);
        }
        if let Some(form) = &self.hotspot_form {
            hotspot_draw::draw(form, frame, area);
        }
        if let Some((_, form)) = &self.secret {
            form.draw(frame, area);
        }
    }
}
