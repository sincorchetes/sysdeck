// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `wl_output`: the screens of the compositor, as they come and go, and what each says of itself
//! (`docs/design/wayland-client.md`).
//!
//! A screen is told to the program once all of what it first says is known (`done`), and again each
//! time that it changes. What it says is bounded: the text is cut, and only its current mode is kept,
//! not the list of every mode it could have.

mod data;
mod events;

pub use data::{LONGEST_TEXT, Mode, OutputData, OutputInfo};

use wayland_client::globals::GlobalList;
use wayland_client::protocol::{wl_output::WlOutput, wl_registry::WlRegistry};
use wayland_client::{Dispatch, Proxy, QueueHandle};

use crate::places::{Place, Places};

/// The most screens that are kept at once.
pub const MOST_OUTPUTS: usize = 64;

/// The version that is bound: 2 is the first with `done` and `scale`, and 4 has the name.
const LEAST_VERSION: u32 = 2;
const MOST_VERSION: u32 = 4;

/// A screen of the compositor.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Output(WlOutput);

impl Output {
    /// What it said of itself, as of its last `done`; `None` before that.
    pub fn info(&self) -> Option<OutputInfo> {
        self.0.data::<OutputData>()?.current()
    }

    /// The object of the protocol: what a surface or a layer is put on.
    pub fn as_proxy(&self) -> &WlOutput {
        &self.0
    }
}

/// The program that is told. A screen that is plugged out is told by `OutputState::removed`, which
/// says which it was, so what is shown on it can be taken down.
pub trait OutputHandler: Sized {
    /// A screen is there, and said what it is.
    fn new_output(&mut self, output: &Output);

    /// A screen said something else of itself (it is another size, another scale).
    fn update_output(&mut self, _output: &Output) {}
}

struct Listed {
    name: u32,
    output: Output,
    _place: Place,
}

/// The screens that are there.
pub struct OutputState {
    outputs: Vec<Listed>,
    places: Places,
}

impl OutputState {
    /// Binds the screens that the compositor has now.
    pub fn new<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Self
    where
        D: Dispatch<WlOutput, OutputData> + OutputHandler + 'static,
    {
        let mut state = Self {
            outputs: Vec::new(),
            places: Places::new(MOST_OUTPUTS),
        };
        let announced: Vec<_> = globals.contents().with_list(|list| {
            list.iter()
                .filter(|global| global.interface == "wl_output")
                .map(|global| (global.name, global.version))
                .collect()
        });
        for (name, version) in announced {
            state.bind(globals.registry(), name, version, queue);
        }
        state
    }

    /// A global was added: binds it if it is a screen that can be kept. Whether it was taken.
    pub fn added<D>(
        &mut self,
        registry: &WlRegistry,
        name: u32,
        interface: &str,
        version: u32,
        queue: &QueueHandle<D>,
    ) -> bool
    where
        D: Dispatch<WlOutput, OutputData> + OutputHandler + 'static,
    {
        interface == "wl_output" && self.bind(registry, name, version, queue)
    }

    fn bind<D>(
        &mut self,
        registry: &WlRegistry,
        name: u32,
        version: u32,
        queue: &QueueHandle<D>,
    ) -> bool
    where
        D: Dispatch<WlOutput, OutputData> + OutputHandler + 'static,
    {
        if version < LEAST_VERSION || self.outputs.iter().any(|listed| listed.name == name) {
            return false;
        }
        let Some(place) = self.places.take() else {
            return false;
        };
        let output = registry.bind(
            name,
            version.min(MOST_VERSION),
            queue,
            OutputData::default(),
        );
        self.outputs.push(Listed {
            name,
            output: Output(output),
            _place: place,
        });
        true
    }

    /// A global was removed: if it was a screen, it is let go and given back, so that what is shown
    /// on it is taken down.
    pub fn removed(&mut self, name: u32) -> Option<Output> {
        let place = self.outputs.iter().position(|listed| listed.name == name)?;
        let listed = self.outputs.remove(place);
        if listed.output.0.version() >= 3 {
            listed.output.0.release();
        }
        Some(listed.output)
    }

    /// The screens that are there, announced or not yet.
    pub fn outputs(&self) -> impl Iterator<Item = &Output> {
        self.outputs.iter().map(|listed| &listed.output)
    }
}

/// Makes a program the one that `wl_output` talks to: `delegate_output!(State)`.
#[macro_export]
macro_rules! delegate_output {
    ($state:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::wayland_client::protocol::wl_output::WlOutput: $crate::output::OutputData
        ] => $crate::output::OutputEvents);
    };
}

/// What `delegate_output!` delegates to.
pub struct OutputEvents;

#[cfg(test)]
mod tests;
