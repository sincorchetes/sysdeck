// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `linux-dmabuf-v1`: a buffer made of memory of the graphics card, to be drawn into by the compositor
//! (`docs/design/screencast.md`). Only what a program that **makes** buffers needs is here: the
//! card is told by the session of capture, not by the feedback of this protocol, so the feedback and
//! the table of formats are not read, and what the compositor says of formats and modifiers
//! (`format`, `modifier`) is not kept: nothing in it can grow.

use std::os::fd::BorrowedFd;

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{Flags, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

/// The most planes a buffer has: the protocol has four.
pub const MOST_PLANES: usize = 4;

/// One plane of a buffer of the card.
#[derive(Debug, Clone, Copy)]
pub struct Plane<'a> {
    pub fd: BorrowedFd<'a>,
    /// Where it starts in the memory, in bytes.
    pub offset: u32,
    /// How long a row is, in bytes.
    pub stride: u32,
}

/// What a buffer is asked for with, and was not given for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// There is no plane, or more than the protocol has.
    Planes,
    /// A size that is not a size.
    Size,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Planes => "a buffer has between one and four planes",
            Self::Size => "a buffer is at least one pixel wide and high",
        })
    }
}

impl std::error::Error for Refused {}

/// The dmabuf of the compositor. Version 3 and up: before it, the modifier cannot be said.
pub struct DmabufState {
    global: ZwpLinuxDmabufV1,
}

impl DmabufState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<ZwpLinuxDmabufV1, ()> + 'static,
    {
        Ok(Self {
            global: globals.bind(queue, 3..=5, ())?,
        })
    }

    /// The version of the protocol that was bound.
    pub fn version(&self) -> u32 {
        self.global.version()
    }

    /// A buffer made of `planes`, which are all laid out as `modifier` says, as big as `size` (width
    /// and height, in pixels) in `format` (a `DRM_FORMAT_*` code). It is made at once: if the compositor
    /// cannot, it is a protocol error and not an answer that comes later.
    pub fn buffer<D>(
        &self,
        planes: &[Plane<'_>],
        modifier: u64,
        size: (i32, i32),
        format: u32,
        queue: &QueueHandle<D>,
    ) -> Result<Buffer, Refused>
    where
        D: Dispatch<ZwpLinuxBufferParamsV1, ()> + Dispatch<WlBuffer, ()> + 'static,
    {
        if planes.is_empty() || planes.len() > MOST_PLANES {
            return Err(Refused::Planes);
        }
        if size.0 <= 0 || size.1 <= 0 {
            return Err(Refused::Size);
        }
        let params = self.global.create_params(queue, ());
        for (index, plane) in (0u32..).zip(planes) {
            params.add(
                plane.fd,
                index,
                plane.offset,
                plane.stride,
                u32::try_from(modifier >> 32).unwrap_or(u32::MAX),
                u32::try_from(modifier & u64::from(u32::MAX)).unwrap_or(u32::MAX),
            );
        }
        let buffer = params.create_immed(size.0, size.1, format, Flags::empty(), queue, ());
        params.destroy();
        Ok(Buffer(buffer))
    }
}

impl Drop for DmabufState {
    fn drop(&mut self) {
        self.global.destroy();
    }
}

/// A buffer of the card. Dropping it lets the compositor forget it.
pub struct Buffer(WlBuffer);

impl Buffer {
    /// The object of the protocol, to attach to what draws into it.
    pub fn as_proxy(&self) -> &WlBuffer {
        &self.0
    }

    /// The number the compositor knows it by.
    pub fn id(&self) -> u32 {
        self.0.id().protocol_id()
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

macro_rules! without_events {
    ($($proxy:ty),+ $(,)?) => {$(
        impl<D> Dispatch<$proxy, (), D> for DmabufState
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

// `format` and `modifier` of the global are not kept; `created` and `failed` of the parameters do not
// come for a buffer that is made at once; and a buffer is not looked at when it is released.
without_events!(ZwpLinuxDmabufV1, ZwpLinuxBufferParamsV1, WlBuffer);

/// Makes a program the one that `DmabufState` talks to: `delegate_dmabuf!(State)`.
#[macro_export]
macro_rules! delegate_dmabuf {
    ($state:ty) => {
        $crate::delegate_dmabuf!(@one $state, wp::linux_dmabuf::zv1::client::zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1);
        $crate::delegate_dmabuf!(@one $state, wp::linux_dmabuf::zv1::client::zwp_linux_buffer_params_v1::ZwpLinuxBufferParamsV1);
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::wayland_client::protocol::wl_buffer::WlBuffer: ()
        ] => $crate::dmabuf::DmabufState);
    };
    (@one $state:ty, $($path:ident)::+) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::$($path)::+: ()
        ] => $crate::dmabuf::DmabufState);
    };
}

#[cfg(test)]
mod tests;
