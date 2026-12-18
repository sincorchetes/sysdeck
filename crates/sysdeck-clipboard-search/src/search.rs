//! What is typed, what is found and what the keys do to it. Nothing here draws or talks to the bus.

use sysdeck_overlay::{Content, Key, Role};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    entry::{Entry, MOST_ENTRIES, MOST_TYPED, find},
    words,
};

/// What the history says to the box, from the thread of the bus.
#[derive(Debug)]
pub enum Event {
    Entries(Vec<Entry>),
    /// The history cannot be reached: it is not running, or it does not answer.
    Failed,
}

/// What the box asks of the thread of the bus.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    /// Put the entry with this id back on the clipboard.
    Select(u64),
    /// Nothing was chosen: go.
    Quit,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Nothing is shown: the history is being listed.
    Waiting,
    Listing,
    Failed,
    /// Something was chosen, or the box was closed: it is gone.
    Done,
}

pub struct Search {
    pub(crate) phase: Phase,
    pub(crate) entries: Vec<Entry>,
    pub(crate) typed: String,
    pub(crate) selected: usize,
    acts: UnboundedSender<Act>,
}

impl Search {
    pub fn new(acts: UnboundedSender<Act>) -> Self {
        Self {
            phase: Phase::Waiting,
            entries: Vec::new(),
            typed: String::new(),
            selected: 0,
            acts,
        }
    }

    /// The places of the entries that what is typed finds.
    pub(crate) fn found(&self) -> Vec<usize> {
        find(&self.entries, &self.typed)
    }

    /// Asks for the chosen entry to be put back. False if nothing is chosen.
    fn choose(&mut self) -> bool {
        let Some(id) = self
            .found()
            .get(self.selected)
            .map(|&at| self.entries[at].id)
        else {
            return false;
        };
        self.finish(Act::Select(id))
    }

    fn listing(&mut self, key: Key) -> bool {
        match key {
            Key::Char(c) if self.typed.chars().count() < MOST_TYPED => {
                self.typed.push(c);
                self.selected = 0;
            }
            Key::Char(_) | Key::Tab => return false,
            Key::Backspace => {
                self.typed.pop();
                self.selected = 0;
            }
            Key::Up => self.selected = self.selected.saturating_sub(1),
            Key::Down => {
                let last = self.found().len().saturating_sub(1);
                self.selected = (self.selected + 1).min(last);
            }
            Key::Enter => return self.choose(),
            Key::Escape => return self.finish(Act::Quit),
        }
        true
    }

    /// The box goes, with nothing of the history left in it, and the bus is told what was asked.
    fn finish(&mut self, act: Act) -> bool {
        self.phase = Phase::Done;
        self.entries.clear();
        self.typed.clear();
        let _ = self.acts.send(act);
        true
    }
}

impl Content for Search {
    type Event = Event;
    const NAMESPACE: &'static str = "sysdeck-clipboard-search";

    fn event(&mut self, event: Event) -> bool {
        match event {
            Event::Entries(mut entries) => {
                entries.truncate(MOST_ENTRIES);
                self.entries = entries;
                self.selected = 0;
                self.phase = Phase::Listing;
            }
            Event::Failed => self.phase = Phase::Failed,
        }
        true
    }

    fn key(&mut self, key: Key) -> bool {
        match self.phase {
            Phase::Listing => self.listing(key),
            Phase::Failed if key == Key::Escape => self.finish(Act::Quit),
            _ => false,
        }
    }

    fn lines(&self) -> Option<Vec<(String, Role)>> {
        match self.phase {
            Phase::Waiting | Phase::Done => None,
            _ => Some(words::words(self)),
        }
    }
}

#[cfg(test)]
mod tests;
