//! What one program may hold at once. A program decides how many surfaces, popups, memory pools,
//! buffers and timelines it makes, and nothing else held it back: one that never stopped making
//! them could use all the memory, the mappings and the descriptors of the compositor, and with
//! them the session. Past its limit a program is cut off, with the error the protocol has for it,
//! as the compositor of any other session would.

use std::sync::atomic::{AtomicUsize, Ordering};

use sysdeck_compositor::reexports::wayland_server::Resource;
use sysdeck_compositor::reexports::wayland_server::backend::protocol::ProtocolError;

use crate::client::ClientState;
use crate::state::State;

/// The most surfaces (windows, subsurfaces, cursors, menus and the rest) a program has at once.
/// A browser with many windows holds some hundreds.
pub const MOST_SURFACES: usize = 4096;
/// The most popups a program has open at once: menus inside menus are a few.
pub const MOST_POPUPS: usize = 128;
/// The most memory pools (`wl_shm_pool`) a program has at once: each is a mapping and a
/// descriptor of ours. A program makes some tens.
pub const MOST_POOLS: usize = 1024;
/// The most buffers (shared memory or dmabuf) a program has at once: a few for each surface.
pub const MOST_BUFFERS: usize = 16_384;
/// The most timelines of explicit sync a program has at once: each is an object of the kernel.
pub const MOST_TIMELINES: usize = 512;

/// `wl_display.error.no_memory`: what the protocol says to a program that asks for too much.
const NO_MEMORY: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thing {
    Surface,
    Popup,
    Pool,
    Buffer,
    Timeline,
}

impl Thing {
    fn most(self) -> usize {
        match self {
            Self::Surface => MOST_SURFACES,
            Self::Popup => MOST_POPUPS,
            Self::Pool => MOST_POOLS,
            Self::Buffer => MOST_BUFFERS,
            Self::Timeline => MOST_TIMELINES,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Surface => "surfaces",
            Self::Popup => "popups",
            Self::Pool => "memory pools",
            Self::Buffer => "buffers",
            Self::Timeline => "timelines",
        }
    }
}

/// How many of each thing a program holds now.
#[derive(Default)]
pub struct Budget {
    surfaces: AtomicUsize,
    popups: AtomicUsize,
    pools: AtomicUsize,
    buffers: AtomicUsize,
    timelines: AtomicUsize,
}

impl Budget {
    fn counter(&self, thing: Thing) -> &AtomicUsize {
        match thing {
            Thing::Surface => &self.surfaces,
            Thing::Popup => &self.popups,
            Thing::Pool => &self.pools,
            Thing::Buffer => &self.buffers,
            Thing::Timeline => &self.timelines,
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
    /// A program made something of this kind (`resource` is its own). One past its limit is
    /// disconnected.
    pub fn count_for(&self, resource: &impl Resource, thing: Thing) {
        let Some(client) = resource.client() else {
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

    /// Something of a program is gone. If the program is gone too, so is its count.
    pub fn discount_for(&self, resource: &impl Resource, thing: Thing) {
        let Some(client) = resource.client() else {
            return;
        };
        if let Some(state) = client.get_data::<ClientState>() {
            state.budget.give_back(thing);
        }
    }
}

#[cfg(test)]
mod tests;
