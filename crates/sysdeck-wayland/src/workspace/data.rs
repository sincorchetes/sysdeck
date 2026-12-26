// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What each object carries with it: how many are alive, and whether this one was admitted.

use std::sync::{Mutex, PoisonError};

use crate::places::{Place, Places};

/// The most workspaces that are kept at once. sysdeck-wm has ten for each screen; a compositor that
/// announces more than this has the rest destroyed and never told to the program.
pub const MOST_WORKSPACES: usize = 1024;

/// The most groups that are kept at once (one for each screen).
pub const MOST_GROUPS: usize = 64;

/// The user data of the manager: the places for the workspaces and the groups.
pub struct ManagerData {
    pub(super) workspaces: Places,
    pub(super) groups: Places,
}

impl Default for ManagerData {
    fn default() -> Self {
        Self {
            workspaces: Places::new(MOST_WORKSPACES),
            groups: Places::new(MOST_GROUPS),
        }
    }
}

/// The user data of a workspace or a group: the place it holds, if it was admitted. What is not
/// admitted is destroyed and what it says is not looked at.
#[derive(Default)]
pub struct Entry {
    place: Mutex<Option<Place>>,
}

impl Entry {
    pub(super) fn admit(&self, place: Option<Place>) -> bool {
        let admitted = place.is_some();
        *self.place.lock().unwrap_or_else(PoisonError::into_inner) = place;
        admitted
    }

    pub(super) fn is_admitted(&self) -> bool {
        self.place
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }
}
