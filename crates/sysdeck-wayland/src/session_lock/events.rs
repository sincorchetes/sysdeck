// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the compositor says of a lock and its surfaces, turned into what the program is told.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::session_lock::v1::client::{
    ext_session_lock_manager_v1::ExtSessionLockManagerV1,
    ext_session_lock_surface_v1::{self, ExtSessionLockSurfaceV1},
    ext_session_lock_v1::{self, ExtSessionLockV1},
};

use super::{Configure, MOST_SIZE, SessionLockHandler, Status};

/// What `delegate_session_lock!` delegates to.
pub struct SessionLockEvents;

/// The user data of a lock: its tag, and what it shares with its handle.
pub struct LockData<T> {
    tag: T,
    status: Arc<Status>,
}

impl<T> LockData<T> {
    pub(super) fn new(tag: T, status: Arc<Status>) -> Self {
        Self { tag, status }
    }
}

/// The user data of a lock surface: its tag, and what it shares with its lock.
pub struct SurfaceData<T> {
    tag: T,
    status: Arc<Status>,
}

impl<T> SurfaceData<T> {
    pub(super) fn new(tag: T, status: Arc<Status>) -> Self {
        Self { tag, status }
    }
}

impl<D> Dispatch<ExtSessionLockV1, LockData<D::Tag>, D> for SessionLockEvents
where
    D: Dispatch<ExtSessionLockV1, LockData<D::Tag>> + SessionLockHandler,
{
    fn event(
        state: &mut D,
        _: &ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        data: &LockData<D::Tag>,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use ext_session_lock_v1::Event;
        let status = &data.status;
        match event {
            // Once, and never after `finished`: what is said again is not told again.
            Event::Locked
                if !status.finished.load(Ordering::Acquire)
                    && !status.locked.swap(true, Ordering::AcqRel) =>
            {
                state.locked(&data.tag);
            }
            Event::Finished if !status.finished.swap(true, Ordering::AcqRel) => {
                state.finished(&data.tag);
            }
            _ => {}
        }
    }
}

impl<D> Dispatch<ExtSessionLockSurfaceV1, SurfaceData<D::Tag>, D> for SessionLockEvents
where
    D: Dispatch<ExtSessionLockSurfaceV1, SurfaceData<D::Tag>> + SessionLockHandler,
{
    fn event(
        state: &mut D,
        surface: &ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        data: &SurfaceData<D::Tag>,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        let ext_session_lock_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        else {
            return;
        };
        if data.status.finished.load(Ordering::Acquire) {
            return;
        }
        // Answered before the program is told, so that what it draws and commits next is of this
        // configure.
        surface.ack_configure(serial);
        let size = (width.min(MOST_SIZE), height.min(MOST_SIZE));
        state.configure(&data.tag, Configure { size });
    }
}

impl<D> Dispatch<ExtSessionLockManagerV1, (), D> for SessionLockEvents
where
    D: Dispatch<ExtSessionLockManagerV1, ()>,
{
    fn event(
        _: &mut D,
        _: &ExtSessionLockManagerV1,
        _: <ExtSessionLockManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        // The manager has no events.
    }
}
