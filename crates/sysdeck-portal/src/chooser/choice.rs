//! What the user is choosing from and what the keys do to it. Nothing is chosen until Enter.

use sysdeck_capture::{Screen, Window};

/// The most things listed: screens first, then windows. The keys 1 to 9 reach the first nine
/// and the arrows all of them.
pub const MOST_ITEMS: usize = 16;

/// What can be shared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Screen(Screen),
    Window(Window),
}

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
    items: Vec<Item>,
    selected: usize,
}

impl Choice {
    /// `None` if there is nothing to choose.
    pub fn new(mut items: Vec<Item>) -> Option<Self> {
        items.truncate(MOST_ITEMS);
        if items.is_empty() {
            return None;
        }
        Some(Self { items, selected: 0 })
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn handle(&mut self, key: Key) -> Verdict {
        let last = self.items.len().saturating_sub(1);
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
