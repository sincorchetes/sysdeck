//! The menu of signals: pick one, confirm it. Sending it is up to the panel.

use crossterm::event::KeyCode;
use sysdeck_core::host::signal::Signal;

use crate::signals::Target;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Choosing,
    /// Waiting for a yes or a no to this signal.
    Confirming(Signal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalMenu {
    pub target: Target,
    /// The highlighted entry of [`Signal::ALL`].
    pub selected: usize,
    pub step: Step,
}

/// What a key did to the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Nothing,
    Close,
    Send(Signal),
}

impl SignalMenu {
    /// A menu for `target`, on the first signal (`SIGTERM`, the polite one).
    pub fn new(target: Target) -> Self {
        Self {
            target,
            selected: 0,
            step: Step::Choosing,
        }
    }

    pub fn highlighted(&self) -> Signal {
        Signal::ALL[self.selected]
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Key {
        match self.step {
            Step::Choosing => self.choose(code),
            Step::Confirming(signal) => self.confirm(code, signal),
        }
    }

    fn choose(&mut self, code: KeyCode) -> Key {
        match code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(Signal::ALL.len() - 1);
            }
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Enter => {
                let signal = self.highlighted();
                if !signal.needs_confirmation() {
                    return Key::Send(signal);
                }
                self.step = Step::Confirming(signal);
            }
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('q' | 'h') => return Key::Close,
            _ => {}
        }
        Key::Nothing
    }

    fn confirm(&mut self, code: KeyCode, signal: Signal) -> Key {
        match code {
            KeyCode::Char('y') | KeyCode::Enter => Key::Send(signal),
            KeyCode::Char('n') | KeyCode::Esc => {
                self.step = Step::Choosing;
                Key::Nothing
            }
            _ => Key::Nothing,
        }
    }
}

#[cfg(test)]
mod tests;
