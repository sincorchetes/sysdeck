//! Typing a limit for a unit: a line of text, read into a [`Limit`], then confirmed.
//! Setting it is up to the panel.

use crossterm::event::KeyCode;
use sysdeck_core::limit::{Limit, LimitError, Limits};

use crate::unit_action::UnitTarget;

/// More than this is not a limit, whatever it says.
const MAX_TYPED: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LimitStep {
    /// Typing, with why the last line was not taken.
    Typing(Option<LimitError>),
    /// Waiting for a yes or a no to this limit.
    Confirming(Limit),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitPrompt {
    pub target: UnitTarget,
    /// What the unit is limited to now, shown while typing.
    pub current: Limits,
    pub text: String,
    pub step: LimitStep,
}

/// What a key did to the prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitKey {
    Nothing,
    Close,
    Apply(Limit),
}

impl LimitPrompt {
    pub fn new(target: UnitTarget, current: Limits) -> Self {
        Self {
            target,
            current,
            text: String::new(),
            step: LimitStep::Typing(None),
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> LimitKey {
        match self.step {
            LimitStep::Typing(_) => self.type_key(code),
            LimitStep::Confirming(limit) => self.confirm_key(code, limit),
        }
    }

    fn type_key(&mut self, code: KeyCode) -> LimitKey {
        match code {
            KeyCode::Char(c) if !c.is_control() && self.text.chars().count() < MAX_TYPED => {
                self.text.push(c);
                self.step = LimitStep::Typing(None);
            }
            KeyCode::Backspace => {
                self.text.pop();
                self.step = LimitStep::Typing(None);
            }
            KeyCode::Enter => {
                self.step = match Limit::parse(&self.text) {
                    Ok(limit) => LimitStep::Confirming(limit),
                    Err(error) => LimitStep::Typing(Some(error)),
                };
            }
            KeyCode::Esc => return LimitKey::Close,
            _ => {}
        }
        LimitKey::Nothing
    }

    fn confirm_key(&mut self, code: KeyCode, limit: Limit) -> LimitKey {
        match code {
            KeyCode::Char('y') | KeyCode::Enter => LimitKey::Apply(limit),
            KeyCode::Char('n') | KeyCode::Esc => {
                self.step = LimitStep::Typing(None);
                LimitKey::Nothing
            }
            _ => LimitKey::Nothing,
        }
    }
}

#[cfg(test)]
mod tests;
