//! The history of the clipboard, in memory and nowhere else: what was copied, newest first, within
//! limits. Nothing here reads the clipboard or talks to the bus. What is kept is wiped when it is
//! dropped, and the history is never written to a file (`docs/design/clipboard.md`).

use std::collections::VecDeque;

use zeroize::Zeroizing;

use crate::{choose::Reads, label};

/// What was copied: a text, or an image with the type it came with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(Zeroizing<String>),
    Image {
        mime: String,
        bytes: Zeroizing<Vec<u8>>,
    },
}

impl Content {
    fn size(&self) -> usize {
        match self {
            Content::Text(text) => text.len(),
            Content::Image { bytes, .. } => bytes.len(),
        }
    }
}

/// How much is kept. All of them are bounded by `settings`, never by what is copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// How many entries are kept.
    pub entries: usize,
    pub text_bytes: usize,
    pub image_bytes: usize,
    /// Whether images are kept at all.
    pub images: bool,
}

/// Most bytes of all the entries together: the oldest go first when it is passed.
pub const TOTAL_BYTES: usize = 64 * 1024 * 1024;

impl Default for Limits {
    fn default() -> Self {
        Self {
            entries: 50,
            text_bytes: 1024 * 1024,
            image_bytes: 16 * 1024 * 1024,
            images: true,
        }
    }
}

/// An entry, as the menu lists it: never the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: u64,
    pub label: String,
    pub image: bool,
}

struct Item {
    id: u64,
    content: Content,
}

pub struct History {
    items: VecDeque<Item>,
    next: u64,
    limits: Limits,
    paused: bool,
}

impl History {
    pub fn new(limits: Limits) -> Self {
        Self {
            items: VecDeque::new(),
            next: 1,
            limits,
            paused: false,
        }
    }

    /// Keeps `content` as the newest entry, and says its id; `None` when it is not kept: the
    /// history is paused, it is an image and images are off, or it is over the limit of its
    /// kind. The same content again only moves to the top.
    pub fn offer(&mut self, content: Content) -> Option<u64> {
        let allowed = match &content {
            Content::Text(_) => content.size() <= self.limits.text_bytes,
            Content::Image { .. } => {
                self.limits.images && content.size() <= self.limits.image_bytes
            }
        };
        if self.paused || !allowed || content.size() == 0 {
            return None;
        }
        if let Some(at) = self.items.iter().position(|item| item.content == content) {
            let item = self.items.remove(at)?;
            let id = item.id;
            self.items.push_front(item);
            return Some(id);
        }
        let id = self.next;
        self.next += 1;
        self.items.push_front(Item { id, content });
        self.trim();
        Some(id)
    }

    /// Drops the oldest until the history is within its limits.
    fn trim(&mut self) {
        while self.items.len() > self.limits.entries.max(1)
            || (self.bytes() > TOTAL_BYTES && self.items.len() > 1)
        {
            self.items.pop_back();
        }
    }

    fn bytes(&self) -> usize {
        self.items.iter().map(|item| item.content.size()).sum()
    }

    /// The newest `most` entries, newest first.
    pub fn list(&self, most: usize) -> Vec<Row> {
        self.items
            .iter()
            .take(most)
            .map(|item| Row {
                id: item.id,
                label: label::of(&item.content),
                image: matches!(item.content, Content::Image { .. }),
            })
            .collect()
    }

    pub fn get(&self, id: u64) -> Option<&Content> {
        self.items
            .iter()
            .find(|item| item.id == id)
            .map(|item| &item.content)
    }

    pub fn delete(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        self.items.len() != before
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// New limits; what no longer fits goes, oldest first. Images go all at once when they are
    /// turned off.
    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
        if !limits.images {
            self.items
                .retain(|item| matches!(item.content, Content::Text(_)));
        }
        self.items.retain(|item| match &item.content {
            Content::Text(_) => item.content.size() <= limits.text_bytes,
            Content::Image { .. } => item.content.size() <= limits.image_bytes,
        });
        self.trim();
    }

    /// What is read of the next copy: nothing while paused, no images when they are off.
    pub fn reads(&self) -> Reads {
        Reads::of(self.limits, self.paused)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests;
