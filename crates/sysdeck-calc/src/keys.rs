//! A key, and what it asks of the calculator. The panel takes every key while it is in front (the
//! line is text), so a letter cannot be a command: the commands are `F2`, the arrows and the
//! `Ctrl` keys. `Tab` and the arrows over the keys are for the panel, which knows where they are.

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
    ToggleView,
    CycleAngle,
    MemoryAdd,
    MemorySubtract,
    MemoryClear,
}

/// What a key asks, if it asks anything. `Alt` and the `Ctrl` keys that mean nothing here are not
/// text either.
pub fn action_of(key: KeyEvent) -> Option<Action> {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Char(letter) if control && !alt => match letter {
            'y' => Some(Action::Copy),
            'u' => Some(Action::ClearLine),
            't' => Some(Action::CycleAngle),
            'p' => Some(Action::MemoryAdd),
            'n' => Some(Action::MemorySubtract),
            'k' => Some(Action::MemoryClear),
            _ => None,
        },
        KeyCode::Char(_) if control || alt => None,
        // The sign that every calculator ends with: the line has no use for it.
        KeyCode::Char('=') => Some(Action::Submit),
        KeyCode::Char(c) => Some(Action::Type(c)),
        KeyCode::Backspace => Some(Action::Backspace),
        KeyCode::Enter => Some(Action::Submit),
        KeyCode::Esc => Some(Action::Escape),
        KeyCode::Up => Some(Action::Older),
        KeyCode::Down => Some(Action::Newer),
        KeyCode::F(2) => Some(Action::ToggleView),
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
            Action::ToggleView => self.toggle_view(),
            Action::CycleAngle => self.cycle_angle(),
            Action::MemoryAdd => self.memory_add(),
            Action::MemorySubtract => self.memory_subtract(),
            Action::MemoryClear => self.memory_clear(),
        }
    }
}

#[cfg(test)]
mod tests;
