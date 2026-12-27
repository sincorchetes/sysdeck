//! The box where the user types the passwords a connection needs (a VPN that asks each
//! time, a WiFi key kept by the session): one line for each, shown as stars.
//! Drawing is in [`crate::secret_form_draw`].

use crossterm::event::KeyCode;
use sysdeck_core::typed::Typed;

/// Longest secret taken, in bytes: the room of a typed secret.
pub const MAX_SECRET: usize = sysdeck_core::typed::MOST;

/// What a key did to the form. The secrets are in no `Debug` of this, so that a log line, a
/// failed comparison or the message of a panic never has them: only how many there are.
#[derive(PartialEq, Eq)]
pub enum SecretOutcome {
    /// Still on screen.
    Open,
    Cancelled,
    /// Every secret was typed: here they are, in the order they were asked.
    Submit(Vec<Typed>),
}

impl std::fmt::Debug for SecretOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open => f.write_str("Open"),
            Self::Cancelled => f.write_str("Cancelled"),
            Self::Submit(secrets) => write!(f, "Submit([hidden; {}])", secrets.len()),
        }
    }
}

pub struct SecretForm {
    /// What the secrets are for, for the title.
    pub(crate) name: String,
    /// What a plugin says to the user, if it says anything.
    pub(crate) message: Option<String>,
    /// The names of the secrets, as the connection calls them.
    pub(crate) keys: Vec<String>,
    values: Vec<Typed>,
    pub(crate) focus: usize,
    /// Enter was pressed with a secret left empty.
    pub(crate) missing: bool,
}

impl SecretForm {
    pub fn new(name: impl Into<String>, message: Option<String>, keys: Vec<String>) -> Self {
        let values = keys.iter().map(|_| Typed::new()).collect();
        Self {
            name: name.into(),
            message,
            keys,
            values,
            focus: 0,
            missing: false,
        }
    }

    /// How many characters are typed in secret `at`; the secret itself is never shown.
    pub(crate) fn typed(&self, at: usize) -> usize {
        self.values.get(at).map_or(0, Typed::count)
    }

    /// Draws the form, in a box in the middle of `area`.
    pub fn draw(&self, frame: &mut ratatui::Frame, area: ratatui::layout::Rect) {
        crate::secret_form_draw::draw(self, frame, area);
    }

    pub fn handle_key(&mut self, code: KeyCode) -> SecretOutcome {
        match code {
            KeyCode::Esc => return SecretOutcome::Cancelled,
            KeyCode::Enter => return self.next_or_submit(),
            KeyCode::Tab | KeyCode::Down => self.move_focus(1),
            KeyCode::BackTab | KeyCode::Up => self.move_focus(-1),
            KeyCode::Char(c) if !c.is_control() => {
                self.missing = false;
                if let Some(value) = self.values.get_mut(self.focus) {
                    // One that does not fit is dropped: a secret is never longer than its room.
                    value.push(c);
                }
            }
            KeyCode::Backspace => {
                self.missing = false;
                if let Some(value) = self.values.get_mut(self.focus) {
                    value.pop();
                }
            }
            _ => {}
        }
        SecretOutcome::Open
    }

    fn move_focus(&mut self, delta: isize) {
        let last = self.values.len().saturating_sub(1);
        self.focus = self.focus.saturating_add_signed(delta).min(last);
    }

    /// Enter goes to the next secret, and on the last one sends them all.
    fn next_or_submit(&mut self) -> SecretOutcome {
        if self.focus + 1 < self.values.len() {
            self.focus += 1;
            return SecretOutcome::Open;
        }
        if self.values.is_empty() || self.values.iter().any(Typed::is_empty) {
            self.missing = true;
            return SecretOutcome::Open;
        }
        SecretOutcome::Submit(std::mem::take(&mut self.values))
    }
}

#[cfg(test)]
mod tests;
