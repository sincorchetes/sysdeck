//! A key, and what it asks of the calculator. The panel takes every key while it is in front (the
//! line is text), so a letter cannot be a command: the commands are `Ctrl` keys and the arrows.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::state::Calculator;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Type(char),
    Backspace,
    Submit,
    Escape,
    Older,
    Newer,
    Copy,
    ClearLine,
}

/// What a key asks, if it asks anything. `Alt` and the `Ctrl` keys that mean nothing here are not
/// text either.
pub fn action_of(key: KeyEvent) -> Option<Action> {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Char('y') if control && !alt => Some(Action::Copy),
        KeyCode::Char('u') if control && !alt => Some(Action::ClearLine),
        KeyCode::Char(_) if control || alt => None,
        KeyCode::Char(c) => Some(Action::Type(c)),
        KeyCode::Backspace => Some(Action::Backspace),
        KeyCode::Enter => Some(Action::Submit),
        KeyCode::Esc => Some(Action::Escape),
        KeyCode::Up => Some(Action::Older),
        KeyCode::Down => Some(Action::Newer),
        _ => None,
    }
}

impl Calculator {
    pub fn act(&mut self, action: Action) {
        match action {
            Action::Type(c) => self.type_char(c),
            Action::Backspace => self.backspace(),
            Action::Submit => self.submit(),
            Action::Escape => self.escape(),
            Action::Older => self.older(),
            Action::Newer => self.newer(),
            Action::Copy => self.copy(),
            Action::ClearLine => self.clear_line(),
        }
    }
}

#[cfg(test)]
mod tests;
