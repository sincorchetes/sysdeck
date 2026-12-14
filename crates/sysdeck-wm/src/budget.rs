//! What one program may hold at once. A program decides how many surfaces and popups it makes,
//! and nothing else held it back: one that never stopped making them could use all the memory
//! of the compositor, and with it the session. Past its limit a program is cut off, with the
//! error the protocol has for it, as the compositor of any other session would.

use std::sync::atomic::{AtomicUsize, Ordering};

use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::backend::protocol::ProtocolError;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

use crate::client::ClientState;
use crate::state::State;

/// The most surfaces (windows, subsurfaces, cursors, menus and the rest) a program has at once.
/// A browser with many windows holds some hundreds.
pub const MOST_SURFACES: usize = 4096;
/// The most popups a program has open at once: menus inside menus are a few.
pub const MOST_POPUPS: usize = 128;

/// `wl_display.error.no_memory`: what the protocol says to a program that asks for too much.
const NO_MEMORY: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thing {
    Surface,
    Popup,
}

impl Thing {
    fn most(self) -> usize {
        match self {
            Self::Surface => MOST_SURFACES,
            Self::Popup => MOST_POPUPS,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Surface => "surfaces",
            Self::Popup => "popups",
        }
    }
}

/// How many of each thing a program holds now.
#[derive(Default)]
pub struct Budget {
    surfaces: AtomicUsize,
    popups: AtomicUsize,
}

impl Budget {
    fn counter(&self, thing: Thing) -> &AtomicUsize {
        match thing {
            Thing::Surface => &self.surfaces,
            Thing::Popup => &self.popups,
        }
    }

    /// Counts one more. Whether the program is past its limit with it. It is counted either
    /// way, so that what it gives back later always has been counted.
    pub fn take(&self, thing: Thing) -> bool {
        let before = self
            .counter(thing)
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |held| {
                Some(held.saturating_add(1))
            })
            .unwrap_or(usize::MAX);
        before >= thing.most()
    }

    pub fn give_back(&self, thing: Thing) {
        let _ = self
            .counter(thing)
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |held| {
                Some(held.saturating_sub(1))
            });
    }

    #[cfg(test)]
    pub fn held(&self, thing: Thing) -> usize {
        self.counter(thing).load(Ordering::Relaxed)
    }
}

impl State {
    /// A program made a surface or a popup. One past its limit is disconnected.
    pub fn count_for(&self, surface: &WlSurface, thing: Thing) {
        let Some(client) = surface.client() else {
            return;
        };
        let Some(state) = client.get_data::<ClientState>() else {
            return;
        };
        if state.budget.take(thing) {
            let message = format!("more than {} {} at once", thing.most(), thing.name());
            client.kill(
                &self.display,
                ProtocolError {
                    code: NO_MEMORY,
                    object_id: 1,
                    object_interface: "wl_display".to_owned(),
                    message,
                },
            );
        }
    }

    /// A surface or a popup of a program is gone. If the program is gone too, so is its count.
    pub fn discount_for(&self, surface: &WlSurface, thing: Thing) {
        let Some(client) = surface.client() else {
            return;
        };
        if let Some(state) = client.get_data::<ClientState>() {
            state.budget.give_back(thing);
        }
    }
}

#[cfg(test)]
mod tests;
