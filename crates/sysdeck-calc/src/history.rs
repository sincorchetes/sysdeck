//! What was calculated, newest first, in memory only: nothing is written to disk, so there is
//! nothing to protect, to corrupt or to bound there. Only the last [`MAX_ENTRIES`] are kept.

use std::collections::VecDeque;

/// The most calculations kept.
pub const MAX_ENTRIES: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// What was typed.
    pub expression: String,
    /// The result as it was shown, with the decimal mark of the language.
    pub shown: String,
}

#[derive(Debug, Default)]
pub struct History {
    entries: VecDeque<Entry>,
}

impl History {
    /// Keeps `entry` as the newest; the oldest goes if there is no room.
    pub fn push(&mut self, entry: Entry) {
        self.entries.push_front(entry);
        self.entries.truncate(MAX_ENTRIES);
    }

    /// The entry that many steps back: 0 is the newest.
    pub fn back(&self, steps: usize) -> Option<&Entry> {
        self.entries.get(steps)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests;
