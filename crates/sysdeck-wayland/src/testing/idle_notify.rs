// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor that has `ext-idle-notify-v1` and follows a script: for each wait that is asked it
//! says idle and back as it was told to, and tells the test what it was asked.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use wayland_protocols::ext::idle_notify::v1::server::{
    ext_idle_notification_v1::{self as notification, ExtIdleNotificationV1 as Notification},
    ext_idle_notifier_v1::{self as notifier, ExtIdleNotifierV1 as Notifier},
};
use wayland_server::protocol::wl_seat::{self, WlSeat};
use wayland_server::{Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New};

/// What the compositor says to each wait that is asked of it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Script {
    /// It says `idled` this many times, one after the other.
    pub idled: usize,
    /// Then it says `resumed` this many times.
    pub resumed: usize,
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// A wait was asked for: its time, in milliseconds.
    Asked(u32),
    /// A wait was taken back.
    Destroyed,
    /// The notifier itself was let go.
    NotifierDestroyed,
}

struct Compositor {
    script: Script,
    told: Sender<Told>,
}

impl GlobalDispatch<Notifier, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<Notifier>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<Notifier, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Notifier,
        request: notifier::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            notifier::Request::GetIdleNotification { id, timeout, .. } => {
                let made = data.init(id, ());
                for _ in 0..state.script.idled {
                    made.idled();
                }
                for _ in 0..state.script.resumed {
                    made.resumed();
                }
                let _ = state.told.send(Told::Asked(timeout));
            }
            notifier::Request::Destroy => {
                let _ = state.told.send(Told::NotifierDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<Notification, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Notification,
        request: notification::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, notification::Request::Destroy) {
            let _ = state.told.send(Told::Destroyed);
        }
    }
}

impl GlobalDispatch<WlSeat, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlSeat>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<WlSeat, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlSeat,
        _: wl_seat::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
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
    handle.create_global::<Compositor, WlSeat, _>(1, ());
    handle.create_global::<Compositor, Notifier, _>(1, ());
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
