// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `wl_shm`: pixels that a program draws, given to the compositor in memory that both can see
//! (`docs/design/wayland-client.md`).
//!
//! **There is no `mmap` here, and so no `unsafe`** (AGENTS.md allows it only in `sysdeck-pam`): the
//! program draws into memory of its own (`Canvas`), and `Pool::submit` writes it into the file that
//! the compositor reads (`write_all_at`) and makes the buffer. The price is one copy of each picture
//! to the kernel, which `docs/design/wayland-client.md` says how much it is.

mod pool;
mod slots;
mod writing;

pub use pool::{Buffer, BufferData, Canvas, Error, MOST_BUFFER, MOST_POOL, PixelFormat, Pool};

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::{wl_shm::WlShm, wl_shm_pool::WlShmPool};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};

/// The shared memory of the compositor. It guarantees two formats (`Argb8888` and `Xrgb8888`), which
/// are the ones that are used, so what else it says (`format`) is not kept.
pub struct ShmState {
    shm: WlShm,
}

impl ShmState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<WlShm, ()> + 'static,
    {
        Ok(Self {
            shm: globals.bind(queue, 1..=1, ())?,
        })
    }

    /// A pool of memory to draw into, which has `size` bytes to begin with and grows as it is needed.
    pub fn pool<D>(&self, size: usize, queue: &QueueHandle<D>) -> Result<Pool, Error>
    where
        D: Dispatch<WlShmPool, ()>
            + Dispatch<wayland_client::protocol::wl_buffer::WlBuffer, BufferData>
            + 'static,
    {
        Pool::new(&self.shm, size, queue)
    }
}

macro_rules! without_events {
    ($($proxy:ty),+ $(,)?) => {$(
        impl<D> Dispatch<$proxy, (), D> for ShmEvents
        where
            D: Dispatch<$proxy, ()>,
        {
            fn event(
                _: &mut D,
                _: &$proxy,
                _: <$proxy as Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<D>,
            ) {
            }
        }
    )+};
}

/// What `delegate_shm!` delegates to.
pub struct ShmEvents;

// `format` is not kept; a pool has no events.
without_events!(WlShm, WlShmPool);

/// Makes a program the one that `wl_shm` talks to: `delegate_shm!(State)`.
#[macro_export]
macro_rules! delegate_shm {
    ($state:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::wayland_client::protocol::wl_shm::WlShm: ()
        ] => $crate::shm::ShmEvents);
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::wayland_client::protocol::wl_shm_pool::WlShmPool: ()
        ] => $crate::shm::ShmEvents);
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::wayland_client::protocol::wl_buffer::WlBuffer: $crate::shm::BufferData
        ] => $crate::shm::ShmEvents);
    };
}

#[cfg(test)]
mod tests;
