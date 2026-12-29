// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! Which parts of the memory of a pool are free to draw into. A part is not free while the program
//! holds its buffer, nor while the compositor does: overwriting what it still reads would be seen as
//! a picture that is half of one and half of the next.

/// A part of the memory of a pool.
struct Slot {
    offset: usize,
    len: usize,
    /// The program still has the buffer (`Buffer` was not dropped).
    handle: bool,
    /// The compositor has it: it was attached and not released yet.
    held: bool,
    /// Made for a buffer, and not given back yet.
    taken: bool,
}

#[derive(Default)]
pub(super) struct Slots {
    slots: Vec<Slot>,
}

impl Slots {
    /// Where the memory ends: what a new part would start at.
    pub(super) fn end(&self) -> usize {
        self.slots
            .iter()
            .map(|slot| slot.offset.saturating_add(slot.len))
            .max()
            .unwrap_or(0)
    }

    /// A part of `len` bytes that is free, if there is one that is at least so big: its place and
    /// where it starts.
    pub(super) fn reuse(&mut self, len: usize) -> Option<(usize, usize)> {
        let place = self
            .slots
            .iter()
            .position(|slot| !slot.taken && slot.len >= len)?;
        let slot = self.slots.get_mut(place)?;
        slot.taken = true;
        slot.handle = true;
        slot.held = false;
        Some((place, slot.offset))
    }

    /// A new part at the end of the memory, which the pool made room for.
    pub(super) fn append(&mut self, len: usize) -> (usize, usize) {
        let offset = self.end();
        self.slots.push(Slot {
            offset,
            len,
            handle: true,
            held: false,
            taken: true,
        });
        (self.slots.len().saturating_sub(1), offset)
    }

    /// Where this part starts, how long it is, and whether the compositor has its buffer.
    pub(super) fn extent(&self, place: usize) -> Option<(usize, usize, bool)> {
        let slot = self.slots.get(place)?;
        Some((slot.offset, slot.len, slot.held))
    }

    /// The compositor has the buffer of this part.
    pub(super) fn attached(&mut self, place: usize) {
        if let Some(slot) = self.slots.get_mut(place) {
            slot.held = true;
        }
    }

    /// The compositor let the buffer go. Whether the buffer is now of nobody, so it is to be destroyed.
    pub(super) fn released(&mut self, place: usize) -> bool {
        let Some(slot) = self.slots.get_mut(place) else {
            return false;
        };
        slot.held = false;
        Self::give_back(slot)
    }

    /// The program let the buffer go. Whether the buffer is now of nobody, so it is to be destroyed.
    pub(super) fn dropped(&mut self, place: usize) -> bool {
        let Some(slot) = self.slots.get_mut(place) else {
            return false;
        };
        slot.handle = false;
        Self::give_back(slot)
    }

    fn give_back(slot: &mut Slot) -> bool {
        let nobody = slot.taken && !slot.handle && !slot.held;
        if nobody {
            slot.taken = false;
        }
        nobody
    }

    /// How many parts are in use.
    #[cfg(test)]
    pub(super) fn in_use(&self) -> usize {
        self.slots.iter().filter(|slot| slot.taken).count()
    }
}
