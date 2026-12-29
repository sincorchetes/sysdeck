// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The shared memory of the compositor of the test: it reads the memory of each buffer when the
//! buffer is made, and tells the test what it found, and which buffer was attached or let go.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::Arc;

use wayland_server::protocol::{
    wl_buffer::{self, WlBuffer},
    wl_shm::{self, Format, WlShm},
    wl_shm_pool::{self, WlShmPool},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, WEnum};

use super::{Compositor, Told};

/// What the compositor saw of a buffer when it was made.
#[derive(Debug, PartialEq, Eq)]
pub struct Made {
    pub offset: i32,
    pub size: (i32, i32),
    pub stride: i32,
    /// The format, as the number of the protocol.
    pub format: u32,
    /// The sum of the bytes of the picture, and its first and last byte.
    pub sum: u64,
    pub first: u8,
    pub last: u8,
}

pub(super) struct Pool(Arc<File>);

/// Where a buffer is in the memory and how to read it again: what a surface that it is attached to
/// is told by.
pub struct Placed {
    pub offset: i32,
    pool: Arc<File>,
    size: (i32, i32),
    stride: i32,
    format: u32,
}

impl Placed {
    /// What the memory of the buffer holds now.
    pub(super) fn made(&self) -> Made {
        let len = usize::try_from(self.stride.max(0)).unwrap_or(0)
            * usize::try_from(self.size.1.max(0)).unwrap_or(0);
        let mut picture = vec![0; len];
        let at = u64::try_from(self.offset.max(0)).unwrap_or(0);
        let _ = self.pool.read_exact_at(&mut picture, at);
        Made {
            offset: self.offset,
            size: self.size,
            stride: self.stride,
            format: self.format,
            sum: picture.iter().map(|byte| u64::from(*byte)).sum(),
            first: picture.first().copied().unwrap_or(0),
            last: picture.last().copied().unwrap_or(0),
        }
    }
}

impl GlobalDispatch<WlShm, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlShm>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let shm = data.init(new, ());
        shm.format(Format::Argb8888);
        shm.format(Format::Xrgb8888);
    }
}

impl Dispatch<WlShm, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlShm,
        request: wl_shm::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let wl_shm::Request::CreatePool { id, fd, size } = request {
            data.init(id, Pool(Arc::new(File::from(fd))));
            let _ = state.told.send(Told::Pool(size));
        }
    }
}

impl Dispatch<WlShmPool, Pool> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlShmPool,
        request: wl_shm_pool::Request,
        pool: &Pool,
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_shm_pool::Request::CreateBuffer {
                id,
                offset,
                width,
                height,
                stride,
                format,
            } => {
                let placed = Placed {
                    offset,
                    pool: Arc::clone(&pool.0),
                    size: (width, height),
                    stride,
                    format: match format {
                        WEnum::Value(format) => format.into(),
                        WEnum::Unknown(number) => number,
                    },
                };
                let made = placed.made();
                state.buffers.push(data.init(id, placed));
                let _ = state.told.send(Told::Buffer(made));
            }
            wl_shm_pool::Request::Resize { size } => {
                let _ = state.told.send(Told::PoolResized(size));
            }
            wl_shm_pool::Request::Destroy => {
                let _ = state.told.send(Told::PoolDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, Placed> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        buffer: &WlBuffer,
        request: wl_buffer::Request,
        placed: &Placed,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, wl_buffer::Request::Destroy) {
            state.buffers.retain(|known| known != buffer);
            let _ = state.told.send(Told::BufferDestroyed(placed.offset));
        }
    }
}

impl Compositor {
    /// The buffer (counting from 0 in the order they were made, among those that are left) is let go.
    pub(super) fn buffer_released(&self, index: usize) {
        if let Some(buffer) = self.buffers.get(index) {
            buffer.release();
        }
    }
}
