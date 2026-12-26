// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `ext-session-lock-v1`: to lock the session and show a screen of our own on every monitor while it is
//! (`docs/design/lock.md`). It is the part of the client where a wrong move costs most, so what the
//! protocol makes fatal (and what would unlock a session by accident) cannot be done from here:
//!
//! - **A lock that is dropped never unlocks.** Only `unlock` does, and only after `locked`; before
//!   it, `unlock` gives the lock back. A lock that was `locked` and is dropped is left as it is: the
//!   session stays locked, as the protocol says it does when the client dies.
//! - **A second lock surface for an output** is refused here (it is a protocol error that the
//!   compositor answers by killing us).
//! - `locked` and `finished` are each told once, and what a lock says after `finished` is not told.
//! - `configure` is answered (`ack_configure`) before the program is told, and the size is cut.

mod events;

pub use events::{LockData, SessionLockEvents, SurfaceData};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use wayland_client::backend::ObjectId;
use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::{wl_output::WlOutput, wl_surface::WlSurface};
use wayland_client::{Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::session_lock::v1::client::{
    ext_session_lock_manager_v1::ExtSessionLockManagerV1,
    ext_session_lock_surface_v1::ExtSessionLockSurfaceV1, ext_session_lock_v1::ExtSessionLockV1,
};

pub use crate::layer_shell::{Configure, MOST_SIZE};
use crate::places::{Place, Places};

/// How many lock surfaces one lock holds: one for each monitor, and no one has more than this.
pub const MOST_SURFACES: usize = 64;

/// The program that is told. `Tag` is what it calls a lock or a surface by, and comes back with each answer.
pub trait SessionLockHandler: Sized {
    type Tag: Send + Sync + 'static;

    /// The session is locked: nothing but the lock surfaces is shown now, and the program is the one
    /// that unlocks. Told once, and never after `finished`.
    fn locked(&mut self, tag: &Self::Tag);

    /// The compositor will not use the lock (it refused, or another one holds it, or it unlocks by
    /// another way). Told once. Drop the lock (or `unlock` it, if `locked` was told before).
    fn finished(&mut self, tag: &Self::Tag);

    /// How big a lock surface is to be. It was answered already: the program draws and commits. Told
    /// each time the compositor says it, and not after `finished`.
    fn configure(&mut self, tag: &Self::Tag, configure: Configure);
}

/// Why a lock surface was not made. The surface that was given is destroyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// There is a lock surface for that output already.
    Duplicate,
    /// `MOST_SURFACES` are held.
    TooMany,
}

/// What a lock and its surfaces share: what was said and which outputs are covered.
#[derive(Default)]
pub(crate) struct Status {
    locked: AtomicBool,
    finished: AtomicBool,
    covered: Mutex<Vec<ObjectId>>,
}

impl Status {
    fn covered(&self) -> std::sync::MutexGuard<'_, Vec<ObjectId>> {
        self.covered.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The manager of the compositor.
pub struct SessionLockState {
    manager: ExtSessionLockManagerV1,
}

impl SessionLockState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<ExtSessionLockManagerV1, ()> + 'static,
    {
        Ok(Self {
            manager: globals.bind(queue, 1..=1, ())?,
        })
    }

    /// Asks to lock the session. The compositor answers with `locked` or `finished`.
    pub fn lock<D>(&self, tag: D::Tag, queue: &QueueHandle<D>) -> SessionLock
    where
        D: SessionLockHandler + Dispatch<ExtSessionLockV1, LockData<D::Tag>> + 'static,
    {
        let status = Arc::new(Status::default());
        let data = LockData::new(tag, Arc::clone(&status));
        SessionLock {
            object: self.manager.lock(queue, data),
            status,
            places: Places::new(MOST_SURFACES),
        }
    }
}

impl Drop for SessionLockState {
    fn drop(&mut self) {
        self.manager.destroy();
    }
}

/// The session lock. **Dropping it does not unlock the session** once it is locked.
pub struct SessionLock {
    object: ExtSessionLockV1,
    status: Arc<Status>,
    places: Places,
}

impl SessionLock {
    /// Whether the compositor said `locked`.
    pub fn is_locked(&self) -> bool {
        self.status.locked.load(Ordering::Acquire)
    }

    /// A lock surface made of `surface` (which has no role and no buffer) for `output`. **The lock
    /// surface owns the surface**: both go when it is dropped, the lock surface first. The compositor
    /// says its size at once (`configure`); nothing is committed before it is answered, and that is
    /// done here.
    pub fn create_surface<D>(
        &self,
        surface: WlSurface,
        output: &WlOutput,
        tag: D::Tag,
        queue: &QueueHandle<D>,
    ) -> Result<LockSurface, Refused>
    where
        D: SessionLockHandler + Dispatch<ExtSessionLockSurfaceV1, SurfaceData<D::Tag>> + 'static,
    {
        let id = output.id();
        let place = match self.take_place(&id) {
            Ok(place) => place,
            Err(refused) => {
                surface.destroy();
                return Err(refused);
            }
        };
        let object = self.object.get_lock_surface(
            &surface,
            output,
            queue,
            SurfaceData::new(tag, Arc::clone(&self.status)),
        );
        Ok(LockSurface {
            object,
            surface,
            output: id,
            status: Arc::clone(&self.status),
            _place: place,
        })
    }

    /// A place for a surface on `id`, which is marked as covered.
    fn take_place(&self, id: &ObjectId) -> Result<Place, Refused> {
        let mut covered = self.status.covered();
        if covered.contains(id) {
            return Err(Refused::Duplicate);
        }
        let place = self.places.take().ok_or(Refused::TooMany)?;
        covered.push(id.clone());
        Ok(place)
    }

    /// Unlocks the session, and the lock is gone. Only after `locked`: before it the lock is given
    /// back, because the protocol makes it fatal. Whoever calls it has to make sure the compositor
    /// read it before leaving (`Connection::roundtrip`).
    pub fn unlock(self) -> Result<(), Self> {
        if !self.is_locked() {
            return Err(self);
        }
        self.object.unlock_and_destroy();
        Ok(())
    }
}

impl Drop for SessionLock {
    fn drop(&mut self) {
        // After `locked` the only way out is `unlock`: to destroy it is a protocol error, and the
        // session stays locked, which is the safe side. A lock that is not locked is taken back; if
        // the compositor locked in the meantime (its `locked` is not read yet), it answers the
        // request with an error, and the session stays locked all the same.
        if !self.is_locked() {
            self.object.destroy();
        }
    }
}

/// A surface that is shown on one output while the session is locked. Dropping it takes it down.
pub struct LockSurface {
    object: ExtSessionLockSurfaceV1,
    surface: WlSurface,
    output: ObjectId,
    status: Arc<Status>,
    _place: Place,
}

impl LockSurface {
    /// The surface that is drawn on: attach and damage it, then `commit`.
    pub fn wl_surface(&self) -> &WlSurface {
        &self.surface
    }

    /// Makes what was drawn happen. Only after the first `configure` was told.
    pub fn commit(&self) {
        self.surface.commit();
    }
}

impl Drop for LockSurface {
    fn drop(&mut self) {
        // The role goes before what it was the role of.
        self.object.destroy();
        self.surface.destroy();
        self.status.covered().retain(|id| *id != self.output);
    }
}

/// Makes a program the one that the session lock talks to: `delegate_session_lock!(State, tag: Tag)`.
#[macro_export]
macro_rules! delegate_session_lock {
    ($state:ty, tag: $tag:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::ext::session_lock::v1::client::ext_session_lock_manager_v1::ExtSessionLockManagerV1: ()
        ] => $crate::session_lock::SessionLockEvents);
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::ext::session_lock::v1::client::ext_session_lock_v1::ExtSessionLockV1: $crate::session_lock::LockData<$tag>
        ] => $crate::session_lock::SessionLockEvents);
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::ext::session_lock::v1::client::ext_session_lock_surface_v1::ExtSessionLockSurfaceV1: $crate::session_lock::SurfaceData<$tag>
        ] => $crate::session_lock::SessionLockEvents);
    };
}

#[cfg(test)]
mod tests;
