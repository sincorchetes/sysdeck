// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor that has `linux-dmabuf-v1` and makes the buffers that are asked of it, and tells
//! the test what it was asked. It does not look into the memory: it is for the requests.

use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use wayland_protocols::wp::linux_dmabuf::zv1::server::{
    zwp_linux_buffer_params_v1::{self as params, ZwpLinuxBufferParamsV1 as Params},
    zwp_linux_dmabuf_v1::{self as dmabuf, ZwpLinuxDmabufV1 as Dmabuf},
};
use wayland_server::protocol::wl_buffer::{self, WlBuffer};
use wayland_server::{Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New};

/// A plane as the compositor was told of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub index: u32,
    pub offset: u32,
    pub stride: u32,
    /// The modifier, put together from its two halves.
    pub modifier: u64,
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// A buffer was made: its planes, size and format.
    Buffer {
        planes: Vec<Seen>,
        size: (i32, i32),
        format: u32,
    },
    ParamsDestroyed,
    BufferDestroyed,
    GlobalDestroyed,
}

struct Compositor {
    told: Sender<Told>,
}

#[derive(Default)]
struct Planes(Mutex<Vec<Seen>>);

impl GlobalDispatch<Dmabuf, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<Dmabuf>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<Dmabuf, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Dmabuf,
        request: dmabuf::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            dmabuf::Request::CreateParams { params_id } => {
                data.init(params_id, Planes::default());
            }
            dmabuf::Request::Destroy => {
                let _ = state.told.send(Told::GlobalDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<Params, Planes> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Params,
        request: params::Request,
        planes: &Planes,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let mut planes = planes.0.lock().unwrap_or_else(PoisonError::into_inner);
        match request {
            params::Request::Add {
                plane_idx,
                offset,
                stride,
                modifier_hi,
                modifier_lo,
                ..
            } => planes.push(Seen {
                index: plane_idx,
                offset,
                stride,
                modifier: (u64::from(modifier_hi) << 32) | u64::from(modifier_lo),
            }),
            params::Request::CreateImmed {
                buffer_id,
                width,
                height,
                format,
                ..
            } => {
                data.init(buffer_id, ());
                let _ = state.told.send(Told::Buffer {
                    planes: planes.clone(),
                    size: (width, height),
                    format,
                });
            }
            params::Request::Destroy => {
                let _ = state.told.send(Told::ParamsDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlBuffer,
        request: wl_buffer::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, wl_buffer::Request::Destroy) {
            let _ = state.told.send(Told::BufferDestroyed);
        }
    }
}

struct NoData;
impl wayland_server::backend::ClientData for NoData {}

/// The client side of a connection to a compositor that offers the protocol at `version`, and what it
/// is asked.
pub fn start(version: u32) -> (UnixStream, Receiver<Told>) {
    let (client, server) = UnixStream::pair().unwrap();
    let mut display = Display::<Compositor>::new().unwrap();
    let mut handle = display.handle();
    handle.set_default_max_buffer_size(crate::testing::ROOM);
    handle.create_global::<Compositor, Dmabuf, _>(version, ());
    handle.insert_client(server, Arc::new(NoData)).unwrap();
    let (told, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let mut state = Compositor { told };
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
