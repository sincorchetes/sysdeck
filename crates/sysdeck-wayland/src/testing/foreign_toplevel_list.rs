// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor that has `ext-foreign-toplevel-list-v1` and follows a script: it lists windows with
//! what each says of itself, and tells the test what it was asked.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use wayland_protocols::ext::foreign_toplevel_list::v1::server::{
    ext_foreign_toplevel_handle_v1::{self as handle, ExtForeignToplevelHandleV1 as Handle},
    ext_foreign_toplevel_list_v1::{self as list, ExtForeignToplevelListV1 as List},
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
};

/// A window that the compositor lists.
#[derive(Debug, Clone, Default)]
pub struct Spec {
    pub identifier: String,
    pub title: String,
    pub app_id: String,
}

/// What the compositor lists when the list is bound.
#[derive(Debug, Clone, Default)]
pub struct Script {
    pub toplevels: Vec<Spec>,
    /// The first window closes, in a step of its own.
    pub then_close_first: bool,
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// The list was stopped (what a program does when it lets it go).
    Stopped,
    /// A window handle was destroyed by the client: the identifier of the window.
    HandleDestroyed(String),
}

struct Compositor {
    script: Script,
    told: Sender<Told>,
}

struct Named(String);

impl GlobalDispatch<List, ()> for Compositor {
    fn bind(
        state: &mut Self,
        handle: &DisplayHandle,
        client: &Client,
        new: New<List>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let list = data.init(new, ());
        let mut first = None;
        for spec in &state.script.toplevels {
            let made = client
                .create_resource::<Handle, Named, Compositor>(
                    handle,
                    list.version(),
                    Named(spec.identifier.clone()),
                )
                .unwrap();
            list.toplevel(&made);
            made.identifier(spec.identifier.clone());
            made.title(spec.title.clone());
            made.app_id(spec.app_id.clone());
            made.done();
            first.get_or_insert(made);
        }
        if let (true, Some(first)) = (state.script.then_close_first, first) {
            first.closed();
        }
    }
}

impl Dispatch<List, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        list: &List,
        request: list::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, list::Request::Stop) {
            let _ = state.told.send(Told::Stopped);
            list.finished();
        }
    }
}

impl Dispatch<Handle, Named> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Handle,
        request: handle::Request,
        named: &Named,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, handle::Request::Destroy) {
            let _ = state.told.send(Told::HandleDestroyed(named.0.clone()));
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
    handle.create_global::<Compositor, List, _>(1, ());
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
