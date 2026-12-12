//! What the user is choosing from and what the keys do to it. No screen is chosen until Enter.

use sysdeck_capture::Screen;

/// The most screens listed: the keys 1 to 9 reach them.
pub const MOST_SCREENS: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    /// A key of a number, counted from one.
    Number(usize),
    Enter,
    Escape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Open,
    Chosen(usize),
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct Choice {
    screens: Vec<Screen>,
    selected: usize,
}

impl Choice {
    /// `None` if there is nothing to choose.
    pub fn new(mut screens: Vec<Screen>) -> Option<Self> {
        screens.truncate(MOST_SCREENS);
        if screens.is_empty() {
            return None;
        }
        Some(Self {
            screens,
            selected: 0,
        })
    }

    pub fn screens(&self) -> &[Screen] {
        &self.screens
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn handle(&mut self, key: Key) -> Verdict {
        let last = self.screens.len().saturating_sub(1);
        match key {
            Key::Up => self.selected = self.selected.saturating_sub(1),
            Key::Down => self.selected = self.selected.saturating_add(1).min(last),
            Key::Number(number) => {
                if let Some(index) = number.checked_sub(1).filter(|index| *index <= last) {
                    self.selected = index;
                }
            }
            Key::Enter => return Verdict::Chosen(self.selected),
            Key::Escape => return Verdict::Cancelled,
        }
        Verdict::Open
    }
}

#[cfg(test)]
mod tests;
