// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a session carries with it: its tag, and what it has said so far.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::types::{Constraints, Format, MOST_FORMATS};

/// The user data of a session of capture.
pub struct SessionData<T> {
    pub(super) tag: T,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// What has arrived since the last `done`.
    arriving: Constraints,
    /// Whether the size was said: a `done` without it says nothing that can be used.
    sized: bool,
    stopped: bool,
}

impl<T> SessionData<T> {
    pub(super) fn new(tag: T) -> Self {
        Self {
            tag,
            state: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // What was written whole is still good if the holder panicked.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn size(&self, width: u32, height: u32) {
        let mut state = self.lock();
        state.arriving.size = (width, height);
        state.sized = true;
    }

    pub(super) fn device(&self, device: Option<u64>) {
        self.lock().arriving.device = device;
    }

    /// A format of the card with its modifiers: kept if there is room, and a format that was said
    /// already is not said twice.
    pub(super) fn format(&self, code: u32, modifiers: Vec<u64>) {
        let mut state = self.lock();
        let formats = &mut state.arriving.formats;
        if formats.len() < MOST_FORMATS && !formats.iter().any(|known| known.code == code) {
            formats.push(Format { code, modifiers });
        }
    }

    /// What was said, if it is to be told: the size was said and the session did not stop. The next
    /// round starts empty, because each round replaces the one before.
    pub(super) fn complete(&self) -> Option<Constraints> {
        let mut state = self.lock();
        let said = std::mem::take(&mut state.arriving);
        let sized = std::mem::take(&mut state.sized);
        (sized && !state.stopped).then_some(said)
    }

    /// The session stopped; whether this is news (it is told once).
    pub(super) fn stop(&self) -> bool {
        !std::mem::replace(&mut self.lock().stopped, true)
    }
}
