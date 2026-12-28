// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor that has `ext-session-lock-v1` and follows a script: it answers the request to lock as
//! it was told to, sizes each lock surface, and tells the test what it was asked, **and what a client
//! did that the protocol makes an error** (it does not close the connection, so the test can tell).

use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use wayland_protocols::ext::session_lock::v1::server::{
    ext_session_lock_manager_v1::{self as manager, ExtSessionLockManagerV1 as Manager},
    ext_session_lock_surface_v1::{self as surface, ExtSessionLockSurfaceV1 as LockSurface},
    ext_session_lock_v1::{self as lock, ExtSessionLockV1 as Lock},
};
use wayland_server::protocol::{
    wl_compositor::{self, WlCompositor},
    wl_output::{self, WlOutput},
    wl_surface::{self, WlSurface},
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
    backend::ObjectId,
};

/// What the compositor answers to the request to lock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reply {
    /// Nothing, yet.
    #[default]
    Silent,
    Locked,
    Finished,
    /// `locked`, and then `finished`.
    LockedThenFinished,
    /// `locked` twice.
    LockedTwice,
    /// `finished` twice.
    FinishedTwice,
    /// `finished`, and then `locked`.
    FinishedThenLocked,
}

/// What the compositor does.
#[derive(Debug, Clone, Default)]
pub struct Script {
    pub reply: Reply,
    /// The sizes each lock surface is told, one `configure` for each, with the serials 1, 2…
    pub configures: Vec<(u32, u32)>,
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// The session was asked to be locked.
    LockAsked,
    /// A lock surface was made.
    SurfaceMade,
    /// A configure was answered, with this serial.
    Acked(u32),
    /// A lock surface was let go.
    SurfaceDestroyed,
    /// The lock was destroyed (it was not locked).
    LockDestroyed,
    /// The session was unlocked.
    Unlocked,
    /// The manager was let go.
    ManagerDestroyed,
    /// A surface was committed.
    Committed,
    /// What the protocol makes an error: a lock destroyed while locked.
    DestroyedWhileLocked,
    /// What the protocol makes an error: unlocked before `locked`.
    UnlockedBeforeLocked,
    /// What the protocol makes an error: a second lock surface for an output.
    DuplicateOutput,
}

struct Compositor {
    script: Script,
    told: Sender<Told>,
}

#[derive(Default)]
struct LockState {
    locked: bool,
    outputs: Vec<ObjectId>,
}

macro_rules! global {
    ($interface:ty) => {
        impl GlobalDispatch<$interface, ()> for Compositor {
            fn bind(
                _: &mut Self,
                _: &DisplayHandle,
                _: &Client,
                new: New<$interface>,
                _: &(),
                data: &mut DataInit<'_, Self>,
            ) {
                data.init(new, ());
            }
        }
    };
}
global!(Manager);
global!(WlOutput);
global!(WlCompositor);

impl Dispatch<Manager, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Manager,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            manager::Request::Lock { id } => {
                let made = data.init(id, Mutex::new(LockState::default()));
                state.reply(&made);
                let _ = state.told.send(Told::LockAsked);
            }
            manager::Request::Destroy => {
                let _ = state.told.send(Told::ManagerDestroyed);
            }
            _ => {}
        }
    }
}

impl Compositor {
    fn reply(&self, made: &Lock) {
        let locked = || {
            made.locked();
            made.data::<Mutex<LockState>>()
                .unwrap()
                .lock()
                .unwrap()
                .locked = true;
        };
        match self.script.reply {
            Reply::Silent => {}
            Reply::Locked => locked(),
            Reply::Finished => made.finished(),
            Reply::LockedThenFinished => {
                locked();
                made.finished();
            }
            Reply::LockedTwice => {
                locked();
                made.locked();
            }
            Reply::FinishedTwice => {
                made.finished();
                made.finished();
            }
            Reply::FinishedThenLocked => {
                made.finished();
                made.locked();
            }
        }
    }
}

impl Dispatch<Lock, Mutex<LockState>> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Lock,
        request: lock::Request,
        data: &Mutex<LockState>,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let mut own = data.lock().unwrap();
        let told = match request {
            lock::Request::GetLockSurface { id, output, .. } => {
                if own.outputs.contains(&output.id()) {
                    let _ = state.told.send(Told::DuplicateOutput);
                }
                own.outputs.push(output.id());
                let made = init.init(id, ());
                for (index, (width, height)) in state.script.configures.iter().enumerate() {
                    made.configure(u32::try_from(index + 1).unwrap(), *width, *height);
                }
                Told::SurfaceMade
            }
            lock::Request::UnlockAndDestroy if own.locked => Told::Unlocked,
            lock::Request::UnlockAndDestroy => Told::UnlockedBeforeLocked,
            lock::Request::Destroy if own.locked => Told::DestroyedWhileLocked,
            lock::Request::Destroy => Told::LockDestroyed,
            _ => return,
        };
        let _ = state.told.send(told);
    }
}

impl Dispatch<LockSurface, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &LockSurface,
        request: surface::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            surface::Request::AckConfigure { serial } => {
                let _ = state.told.send(Told::Acked(serial));
            }
            surface::Request::Destroy => {
                let _ = state.told.send(Told::SurfaceDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: wl_output::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WlCompositor, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlCompositor,
        request: wl_compositor::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let wl_compositor::Request::CreateSurface { id } = request {
            data.init(id, ());
        }
    }
}

impl Dispatch<WlSurface, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlSurface,
        request: wl_surface::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, wl_surface::Request::Commit) {
            let _ = state.told.send(Told::Committed);
        }
    }
}

struct NoData;
impl wayland_server::backend::ClientData for NoData {}

/// The client side of a connection to a compositor that follows `script`, and what it is asked.
pub fn start(script: Script) -> (UnixStream, Receiver<Told>) {
    let (client, server) = UnixStream::pair().unwrap();
    let mut display = Display::<Compositor>::new().unwrap();
    let mut handle = display.handle();
    handle.set_default_max_buffer_size(crate::testing::ROOM);
    handle.create_global::<Compositor, WlOutput, _>(4, ());
    handle.create_global::<Compositor, WlCompositor, _>(1, ());
    handle.create_global::<Compositor, Manager, _>(1, ());
    handle.insert_client(server, Arc::new(NoData)).unwrap();
    let (told, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let mut state = Compositor { script, told };
        loop {
            if display.dispatch_clients(&mut state).is_err() {
                return;
            }
            let _ = display.flush_clients();
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    (client, heard)
}
