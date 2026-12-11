//! What is waiting to be seen: a pile of notifications and at most one passing notice.

use std::time::Instant;

use crate::notice::Notice;

/// Kept at most; the oldest goes when another comes.
const MOST: usize = 32;
/// Seen at once.
pub const VISIBLE: usize = 4;

/// Why a notification went away, with the numbers of the specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Expired = 1,
    Dismissed = 2,
    Closed = 3,
}

struct Kept {
    id: u32,
    notice: Notice,
    until: Option<Instant>,
}

#[derive(Default)]
pub struct Store {
    /// From the oldest to the newest.
    pile: Vec<Kept>,
    passing: Option<Kept>,
}

impl Store {
    /// Shows a notice under `id`, in the place of the one that had it. Returns the ids pushed
    /// out to make room.
    pub fn add(&mut self, id: u32, notice: Notice, now: Instant) -> Vec<u32> {
        let until = notice.lasts.map(|lasts| now + lasts);
        let kept = Kept { id, notice, until };
        if kept.notice.passing {
            self.passing = Some(kept);
            return Vec::new();
        }
        if let Some(old) = self.pile.iter_mut().find(|old| old.id == id) {
            *old = kept;
            return Vec::new();
        }
        self.pile.push(kept);
        let over = self.pile.len().saturating_sub(MOST);
        self.pile.drain(..over).map(|old| old.id).collect()
    }

    /// True if there was one with that id.
    pub fn remove(&mut self, id: u32) -> bool {
        if self.passing.as_ref().is_some_and(|kept| kept.id == id) {
            self.passing = None;
            return true;
        }
        let before = self.pile.len();
        self.pile.retain(|kept| kept.id != id);
        self.pile.len() != before
    }

    /// Takes away what has been there long enough, and says which.
    pub fn expire(&mut self, now: Instant) -> Vec<u32> {
        let due = |kept: &Kept| kept.until.is_some_and(|until| until <= now);
        let mut gone: Vec<u32> = self.pile.iter().filter(|k| due(k)).map(|k| k.id).collect();
        self.pile.retain(|kept| !due(kept));
        if self.passing.as_ref().is_some_and(due) {
            gone.extend(self.passing.take().map(|kept| kept.id));
        }
        gone
    }

    /// When the next one is due to go.
    pub fn next_deadline(&self) -> Option<Instant> {
        let kept = self.pile.iter().chain(&self.passing);
        kept.filter_map(|kept| kept.until).min()
    }

    /// The ones seen, the newest first.
    pub fn visible(&self) -> impl Iterator<Item = (u32, &Notice)> {
        let newest = self.pile.iter().rev().take(VISIBLE);
        newest.map(|kept| (kept.id, &kept.notice))
    }

    pub fn passing(&self) -> Option<&Notice> {
        self.passing.as_ref().map(|kept| &kept.notice)
    }
}

#[cfg(test)]
mod tests;
