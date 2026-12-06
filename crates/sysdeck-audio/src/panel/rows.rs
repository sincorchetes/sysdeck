//! The rows of the list and the cursor on them.

use super::{AudioPanel, PAGE};
use crate::model::{Card, Device, Snapshot, Stream};

/// What a row is, by the number the server gave it, which is what keeps the cursor on it when
/// the list changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Output(u32),
    Input(u32),
    Stream(u32),
    Card(u32),
}

/// A row of the list, borrowed from the reading.
#[derive(Debug, Clone, Copy)]
pub enum Row<'a> {
    Device(&'a Device),
    Stream(&'a Stream),
    Card(&'a Card),
}

impl Row<'_> {
    pub fn key(&self) -> Key {
        match self {
            Row::Device(d) if d.output => Key::Output(d.index),
            Row::Device(d) => Key::Input(d.index),
            Row::Stream(s) => Key::Stream(s.index),
            Row::Card(c) => Key::Card(c.index),
        }
    }
}

/// Every row, in the order they are drawn: outputs, inputs, applications, cards.
pub fn rows(snapshot: &Snapshot) -> Vec<Row<'_>> {
    let devices = |output| {
        snapshot
            .devices
            .iter()
            .filter(move |d| d.output == output)
            .map(Row::Device)
    };
    devices(true)
        .chain(devices(false))
        .chain(snapshot.streams.iter().map(Row::Stream))
        .chain(snapshot.cards.iter().map(Row::Card))
        .collect()
}

impl AudioPanel {
    pub(crate) fn rows(&self) -> Vec<Row<'_>> {
        self.snapshot.as_ref().map(rows).unwrap_or_default()
    }

    /// Where the cursor is: the row it is on, or the first if that one is gone.
    pub(crate) fn cursor(&self) -> usize {
        let rows = self.rows();
        self.selected
            .and_then(|key| rows.iter().position(|r| r.key() == key))
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<Row<'_>> {
        self.rows().get(self.cursor()).copied()
    }

    /// Moves the cursor `by` rows, stopping at both ends.
    pub(super) fn step(&mut self, by: isize) {
        let rows = self.rows();
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let at = self.cursor().saturating_add_signed(by).min(last);
        self.selected = rows.get(at).map(Row::key);
    }

    pub(super) fn jump(&mut self, to_end: bool) {
        self.step(if to_end {
            isize::MAX / 2
        } else {
            isize::MIN / 2
        });
    }

    pub(super) fn page(&mut self, down: bool) {
        self.step(if down { PAGE } else { -PAGE });
    }
}
