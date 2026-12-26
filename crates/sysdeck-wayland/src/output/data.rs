// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What a screen says of itself, kept as it arrives and shown whole at `done`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use wayland_client::protocol::wl_output::Transform;

/// The longest text that is kept of a screen (its name, description, maker and model), in bytes.
pub const LONGEST_TEXT: usize = 255;

/// The mode that a screen is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    /// Pixels, width and height.
    pub size: (i32, i32),
    /// Thousandths of a hertz.
    pub refresh: i32,
}

/// What a screen says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputInfo {
    pub name: Option<String>,
    pub description: Option<String>,
    pub make: String,
    pub model: String,
    /// The factor that a program draws for (`1` is the pixels of the screen).
    pub scale: i32,
    /// Where it is among the others, in logical places.
    pub position: (i32, i32),
    /// How big it is, in millimeters.
    pub physical_size: (i32, i32),
    /// The mode it is in now, if it said.
    pub mode: Option<Mode>,
    pub transform: Transform,
}

impl Default for OutputInfo {
    fn default() -> Self {
        Self {
            name: None,
            description: None,
            make: String::new(),
            model: String::new(),
            scale: 1,
            position: (0, 0),
            physical_size: (0, 0),
            mode: None,
            transform: Transform::Normal,
        }
    }
}

/// The user data of a screen: what it said since its last `done`, and what it said at that one.
#[derive(Default)]
pub struct OutputData {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    arriving: OutputInfo,
    done: Option<OutputInfo>,
}

impl OutputData {
    fn lock(&self) -> MutexGuard<'_, State> {
        // What was written whole is still good if the holder panicked.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn say(&self, apply: impl FnOnce(&mut OutputInfo)) {
        apply(&mut self.lock().arriving);
    }

    /// Everything that was said is now what the screen is. Whether it is the first time.
    pub(super) fn complete(&self) -> bool {
        let mut state = self.lock();
        let first = state.done.is_none();
        state.done = Some(state.arriving.clone());
        first
    }

    pub(crate) fn current(&self) -> Option<OutputInfo> {
        self.lock().done.clone()
    }
}
