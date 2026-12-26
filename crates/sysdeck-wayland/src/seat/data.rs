// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a seat can do, kept as the compositor says it.

use std::sync::{Mutex, PoisonError};

use wayland_client::protocol::wl_seat::Capability as Wire;

use super::Capability;

/// The user data of a seat: what it could do the last time it said.
pub struct SeatData {
    now: Mutex<Wire>,
}

impl Default for SeatData {
    fn default() -> Self {
        Self {
            now: Mutex::new(Wire::empty()),
        }
    }
}

fn list(wire: Wire) -> Vec<Capability> {
    [
        (Wire::Pointer, Capability::Pointer),
        (Wire::Keyboard, Capability::Keyboard),
        (Wire::Touch, Capability::Touch),
    ]
    .into_iter()
    .filter(|(bit, _)| wire.contains(*bit))
    .map(|(_, capability)| capability)
    .collect()
}

impl SeatData {
    pub(super) fn now(&self) -> Vec<Capability> {
        list(*self.now.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The seat says what it can do: what it can now and could not, and what it could and cannot now.
    pub(super) fn change(&self, said: Wire) -> (Vec<Capability>, Vec<Capability>) {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        let before = std::mem::replace(&mut *now, said);
        (list(said.difference(before)), list(before.difference(said)))
    }
}
