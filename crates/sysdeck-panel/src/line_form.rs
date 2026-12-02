//! A box with one line to type in (a path, a name), which is shown as typed.
//! Drawing is in [`crate::line_form_draw`].

use crossterm::event::KeyCode;

/// Longest text taken, in bytes: longer than any path.
pub const MAX_LINE: usize = 4096;

/// What a key did to the form.
#[derive(Debug, PartialEq, Eq)]
pub enum LineOutcome {
    /// Still on screen.
    Open,
    Cancelled,
    /// `Enter` with something typed: here it is.
    Submit(String),
}

pub struct LineForm {
    pub(crate) title: String,
    pub(crate) question: String,
    pub(crate) text: String,
}

impl LineForm {
    pub fn new(title: impl Into<String>, question: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            question: question.into(),
            text: String::new(),
        }
    }

    /// The form with `text` already typed, to be edited (the name of what is renamed).
    #[must_use]
    pub fn prefilled(mut self, text: &str) -> Self {
        self.text = text.chars().take(MAX_LINE).collect();
        self
    }

    /// Draws the form, in a box in the middle of `area`.
    pub fn draw(&self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        crate::line_form_draw::draw(self, frame, area);
    }

    pub fn handle_key(&mut self, code: KeyCode) -> LineOutcome {
        match code {
            KeyCode::Esc => return LineOutcome::Cancelled,
            KeyCode::Enter if !self.text.trim().is_empty() => {
                return LineOutcome::Submit(self.text.trim().to_owned());
            }
            KeyCode::Char(c) if !c.is_control() && self.text.len() + c.len_utf8() <= MAX_LINE => {
                self.text.push(c);
            }
            KeyCode::Backspace => {
                self.text.pop();
            }
            _ => {}
        }
        LineOutcome::Open
    }
}

#[cfg(test)]
mod tests;
