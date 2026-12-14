//! What the user is choosing from and what the keys do to it. Nothing is chosen until Enter.

use std::collections::BTreeSet;

use sysdeck_capture::{Screen, Window};

/// The most things listed: screens first, then windows. The keys 1 to 9 reach the first nine
/// and the arrows all of them.
pub const MOST_ITEMS: usize = 16;

/// The most things that may be shared at once, when the program asks for several.
pub const MOST_MARKED: usize = 8;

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
    /// Marks or unmarks the one waiting, if several may be shared.
    Space,
    Enter,
    Escape,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Open,
    /// What to share, in the order of the list: never empty.
    Chosen(Vec<usize>),
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct Choice {
    items: Vec<Item>,
    selected: usize,
    /// Whether several may be shared at once.
    several: bool,
    marked: BTreeSet<usize>,
}

impl Choice {
    /// `None` if there is nothing to choose.
    pub fn new(mut items: Vec<Item>) -> Option<Self> {
        items.truncate(MOST_ITEMS);
        if items.is_empty() {
            return None;
        }
        Some(Self {
            items,
            selected: 0,
            several: false,
            marked: BTreeSet::new(),
        })
    }

    /// Lets the user mark several things to share at once.
    pub fn several(mut self, several: bool) -> Self {
        self.several = several;
        self
    }

    pub fn is_several(&self) -> bool {
        self.several
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn is_marked(&self, index: usize) -> bool {
        self.marked.contains(&index)
    }

    fn toggle(&mut self) {
        if !self.marked.remove(&self.selected) && self.marked.len() < MOST_MARKED {
            self.marked.insert(self.selected);
        }
    }

    /// What Enter shares: what is marked, or if nothing is, the one waiting.
    fn chosen(&self) -> Vec<usize> {
        if self.several && !self.marked.is_empty() {
            self.marked.iter().copied().collect()
        } else {
            vec![self.selected]
        }
    }

    /// A click on a line of the list: it waits there, and a second click on the one already
    /// waiting shares it. With several to share, a click marks or unmarks it instead.
    pub fn click(&mut self, index: usize) -> Verdict {
        if index >= self.items.len() {
            return Verdict::Open;
        }
        let already = self.selected == index;
        self.selected = index;
        if self.several {
            self.toggle();
        } else if already {
            return Verdict::Chosen(vec![index]);
        }
        Verdict::Open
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
            Key::Space => {
                if self.several {
                    self.toggle();
                }
            }
            Key::Enter => return Verdict::Chosen(self.chosen()),
            Key::Escape => return Verdict::Cancelled,
        }
        Verdict::Open
    }
}

#[cfg(test)]
mod tests;
