// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The rest of the compositor of the test: the globals that a window needs, and the thread it runs in.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use wayland_protocols::wp::color_management::v1::server::wp_color_manager_v1::WpColorManagerV1 as Manager;
use wayland_server::protocol::{
    wl_compositor::{self, WlCompositor},
    wl_output::WlOutput,
    wl_surface::WlSurface,
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
};

use super::fake::{Compositor, Seen};

impl GlobalDispatch<WlCompositor, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlCompositor>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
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
        _: &mut Self,
        _: &Client,
        _: &WlSurface,
        _: <WlSurface as Resource>::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl GlobalDispatch<WlOutput, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlOutput>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<WlOutput, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: <WlOutput as Resource>::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

struct NoData;
impl wayland_server::backend::ClientData for NoData {}

/// The client side of a connection to a compositor that runs in a thread, and what it saw.
pub fn start() -> (UnixStream, Receiver<Seen>) {
    let (client, server) = UnixStream::pair().unwrap();
    let mut display = Display::<Compositor>::new().unwrap();
    let mut handle = display.handle();
    handle.set_default_max_buffer_size(crate::testing::ROOM);
    handle.create_global::<Compositor, Manager, _>(2, ());
    handle.create_global::<Compositor, WlCompositor, _>(6, ());
    handle.create_global::<Compositor, WlOutput, _>(4, ());
    handle.insert_client(server, Arc::new(NoData)).unwrap();
    let (seen, told) = mpsc::channel();
    std::thread::spawn(move || {
        let mut state = Compositor {
            seen,
            later: Vec::new(),
            changed: false,
        };
        loop {
            if display.dispatch_clients(&mut state).is_err() {
                return;
            }
            for info in state.later.drain(..) {
                info.done();
            }
            let _ = display.flush_clients();
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    (client, told)
}
