//! A key, and what it asks of the Finder. The line is text, so a letter cannot be a command: the commands
//! are the arrows, `Enter` and the `Ctrl` keys.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::state::Finder;

/// How many rows `PageUp` and `PageDown` go.
const PAGE: isize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Type(char),
    Backspace,
    ClearLine,
    Escape,
    Up,
    Down,
    PageUp,
    PageDown,
    Copy,
    Reveal,
    ScanNow,
}

/// What a key asks, if it asks anything. `Alt` and the `Ctrl` keys that mean nothing here are not text.
pub fn action_of(key: KeyEvent) -> Option<Action> {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Char(letter) if control && !alt => match letter {
            'y' => Some(Action::Copy),
            'r' => Some(Action::ScanNow),
            'u' => Some(Action::ClearLine),
            _ => None,
        },
        KeyCode::Char(_) if control || alt => None,
        KeyCode::Char(c) => Some(Action::Type(c)),
        KeyCode::Backspace => Some(Action::Backspace),
        KeyCode::Enter => Some(Action::Reveal),
        KeyCode::Esc => Some(Action::Escape),
        KeyCode::Up => Some(Action::Up),
        KeyCode::Down => Some(Action::Down),
        KeyCode::PageUp => Some(Action::PageUp),
        KeyCode::PageDown => Some(Action::PageDown),
        _ => None,
    }
}

impl Finder {
    pub fn act(&mut self, action: Action) {
        match action {
            Action::Type(c) => self.type_char(c),
            Action::Backspace => self.backspace(),
            Action::ClearLine => self.clear_line(),
            Action::Escape => self.escape(),
            Action::Up => self.move_by(-1),
            Action::Down => self.move_by(1),
            Action::PageUp => self.move_by(-PAGE),
            Action::PageDown => self.move_by(PAGE),
            Action::Copy => self.ask_copy(),
            Action::Reveal => self.ask_reveal(),
            Action::ScanNow => self.ask_scan(),
        }
    }
}

#[cfg(test)]
mod tests;
