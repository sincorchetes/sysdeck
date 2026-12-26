// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the compositor says of a layer, turned into what the program is told.

use std::sync::atomic::{AtomicBool, Ordering};

use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::ZwlrLayerShellV1,
    zwlr_layer_surface_v1::{self, ZwlrLayerSurfaceV1},
};

use super::{Configure, LayerHandler, LayerShellEvents};

/// The most that a side of a layer is told to be: more is not a screen, and a program that draws
/// what it is told would ask for more memory than there is.
pub const MOST_SIZE: u32 = 16_384;

/// The user data of a layer: its tag, and whether it was taken away.
pub struct LayerData<T> {
    tag: T,
    closed: AtomicBool,
}

impl<T> LayerData<T> {
    pub(super) fn new(tag: T) -> Self {
        Self {
            tag,
            closed: AtomicBool::new(false),
        }
    }
}

impl<D> Dispatch<ZwlrLayerSurfaceV1, LayerData<D::Tag>, D> for LayerShellEvents
where
    D: Dispatch<ZwlrLayerSurfaceV1, LayerData<D::Tag>> + LayerHandler,
{
    fn event(
        state: &mut D,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        data: &LayerData<D::Tag>,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use zwlr_layer_surface_v1::Event;
        // What a layer says after it was closed is not looked at.
        if data.closed.load(Ordering::Acquire) {
            return;
        }
        match event {
            Event::Configure {
                serial,
                width,
                height,
            } => {
                // Answered before the program is told, so that what it draws and commits next is
                // of this configure.
                layer.ack_configure(serial);
                let size = (width.min(MOST_SIZE), height.min(MOST_SIZE));
                state.configure(&data.tag, Configure { size });
            }
            Event::Closed if !data.closed.swap(true, Ordering::AcqRel) => {
                state.closed(&data.tag);
            }
            _ => {}
        }
    }
}

impl<D> Dispatch<ZwlrLayerShellV1, (), D> for LayerShellEvents
where
    D: Dispatch<ZwlrLayerShellV1, ()>,
{
    fn event(
        _: &mut D,
        _: &ZwlrLayerShellV1,
        _: <ZwlrLayerShellV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        // The shell has no events.
    }
}
