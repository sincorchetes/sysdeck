//! What is typed, what is found and what the keys do to it. Nothing here draws or talks to the bus.

use sysdeck_overlay::{Content, Key, Role};
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    entry::{Entry, MOST_ENTRIES, MOST_TYPED, find},
    words,
};

/// Why there is nothing to search in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    NoVault,
    Locked,
    Bus,
}

/// What the keyring says to the box, from the thread of the bus.
#[derive(Debug)]
pub enum Event {
    Entries(Vec<Entry>),
    Failed(Fail),
}

/// What the box asks of the thread of the bus.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    /// Copy the secret (or the code of now) of this entry.
    Secret { id: String, one_time: bool },
    /// Copy this text, which is not a secret.
    Text(String),
    /// Nothing was chosen: go.
    Quit,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Nothing is shown: the keyring is being opened, perhaps by its own window.
    Waiting,
    Listing,
    Failed(Fail),
    /// Something was chosen: the box is gone and the copy is made.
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

    fn choose(&mut self, act: impl FnOnce(&Entry) -> Option<Act>) -> bool {
        let found = self.found();
        let Some(act) = found
            .get(self.selected)
            .and_then(|&at| act(&self.entries[at]))
        else {
            return false;
        };
        self.phase = Phase::Done;
        self.entries.clear();
        self.typed.clear();
        let _ = self.acts.send(act);
        true
    }

    fn listing(&mut self, key: Key) -> bool {
        match key {
            Key::Char(c) if self.typed.chars().count() < MOST_TYPED => {
                self.typed.push(c);
                self.selected = 0;
            }
            Key::Char(_) => return false,
            Key::Backspace => {
                self.typed.pop();
                self.selected = 0;
            }
            Key::Up => self.selected = self.selected.saturating_sub(1),
            Key::Down => {
                let last = self.found().len().saturating_sub(1);
                self.selected = (self.selected + 1).min(last);
            }
            Key::Enter => {
                return self.choose(|entry| {
                    Some(Act::Secret {
                        id: entry.id.clone(),
                        one_time: entry.one_time,
                    })
                });
            }
            Key::Tab => {
                return self.choose(|entry| {
                    (!entry.user.is_empty()).then(|| Act::Text(entry.user.clone()))
                });
            }
            Key::Escape => return self.quit(),
        }
        true
    }

    fn quit(&mut self) -> bool {
        self.phase = Phase::Done;
        self.entries.clear();
        self.typed.clear();
        let _ = self.acts.send(Act::Quit);
        true
    }
}

impl Content for Search {
    type Event = Event;
    const NAMESPACE: &'static str = "sysdeck-keyring-search";

    fn event(&mut self, event: Event) -> bool {
        match event {
            Event::Entries(mut entries) => {
                entries.truncate(MOST_ENTRIES);
                self.entries = entries;
                self.selected = 0;
                self.phase = Phase::Listing;
            }
            Event::Failed(fail) => self.phase = Phase::Failed(fail),
        }
        true
    }

    fn key(&mut self, key: Key) -> bool {
        match self.phase {
            Phase::Listing => self.listing(key),
            Phase::Failed(_) if key == Key::Escape => self.quit(),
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
