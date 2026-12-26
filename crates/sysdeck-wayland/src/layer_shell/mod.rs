// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `wlr-layer-shell`: surfaces that are put on a screen above the windows or below them (a bar, the
//! notices, a menu, a window that asks for the keyboard) (`docs/design/wayland-client.md`).
//!
//! The order that the protocol asks for is kept here, so a program cannot get it wrong: the layer is
//! made from a surface that has no buffer yet; what the compositor says (`configure`) is answered
//! (`ack_configure`) before the program is told; and what was made is let go in the order the
//! protocol needs: the layer first, then the surface it was made on.

mod events;

pub use events::{LayerData, MOST_SIZE};
pub use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::Layer,
    zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity},
};

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::{wl_output::WlOutput, wl_surface::WlSurface};
use wayland_client::{Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::ZwlrLayerShellV1, zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
};

use crate::compositor::Region;

/// What the compositor said of a layer: how big it is to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Configure {
    /// Pixels, width and height; `0` in one of them is the compositor leaving it to the program.
    pub size: (u32, u32),
}

/// The program that is told. `Tag` is what it calls a layer by (a screen, a menu): it comes back
/// with each answer, so no table of objects is needed.
pub trait LayerHandler: Sized {
    type Tag: Send + Sync + 'static;

    /// The compositor says how big the layer is to be. It was already answered (`ack_configure`):
    /// the program draws and commits. It is told each time the compositor says it.
    fn configure(&mut self, tag: &Self::Tag, configure: Configure);

    /// The compositor took the layer away (the screen it was on went, or it asked to). It is told once;
    /// nothing more is told of it.
    fn closed(&mut self, tag: &Self::Tag);
}

/// The layer shell of the compositor.
pub struct LayerShellState {
    shell: ZwlrLayerShellV1,
}

impl LayerShellState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<ZwlrLayerShellV1, ()> + 'static,
    {
        Ok(Self {
            shell: globals.bind(queue, 1..=4, ())?,
        })
    }

    /// A layer made of `surface` (which has no buffer yet), on `output` or where the compositor
    /// chooses, at `layer`, called `namespace`. **The layer owns the surface**: both are destroyed when
    /// it is dropped, the layer first. The first `commit` asks the compositor for its first `configure`.
    pub fn create<D>(
        &self,
        surface: WlSurface,
        output: Option<&WlOutput>,
        layer: Layer,
        namespace: &str,
        tag: D::Tag,
        queue: &QueueHandle<D>,
    ) -> LayerSurface
    where
        D: LayerHandler + Dispatch<ZwlrLayerSurfaceV1, LayerData<D::Tag>> + 'static,
    {
        let object = self.shell.get_layer_surface(
            &surface,
            output,
            layer,
            namespace.to_owned(),
            queue,
            LayerData::new(tag),
        );
        LayerSurface { object, surface }
    }
}

impl Drop for LayerShellState {
    fn drop(&mut self) {
        if self.shell.version() >= 3 {
            self.shell.destroy();
        }
    }
}

/// A surface that is put on a screen. Dropping it takes it down.
pub struct LayerSurface {
    object: ZwlrLayerSurfaceV1,
    surface: WlSurface,
}

impl LayerSurface {
    /// The surface that is drawn on: attach and damage it, then `commit` the layer.
    pub fn wl_surface(&self) -> &WlSurface {
        &self.surface
    }

    /// How big the layer asks to be; `0` in one of them with both opposite edges in the anchor is
    /// the whole of that side.
    pub fn set_size(&self, width: u32, height: u32) {
        self.object.set_size(width, height);
    }

    pub fn set_anchor(&self, anchor: Anchor) {
        self.object.set_anchor(anchor);
    }

    /// The space around the layer, in pixels: top, right, bottom and left.
    pub fn set_margin(&self, top: i32, right: i32, bottom: i32, left: i32) {
        self.object.set_margin(top, right, bottom, left);
    }

    /// How much of the edge it is anchored to is kept free of windows: `-1` is no such claim and
    /// the layer is put over whatever is there, `0` is a layer that is moved out of the way.
    pub fn set_exclusive_zone(&self, zone: i32) {
        self.object.set_exclusive_zone(zone);
    }

    pub fn set_keyboard_interactivity(&self, interactivity: KeyboardInteractivity) {
        self.object.set_keyboard_interactivity(interactivity);
    }

    pub fn set_layer(&self, layer: Layer) {
        self.object.set_layer(layer);
    }

    /// Where the layer takes the pointer: `None` is the whole of it.
    pub fn set_input_region(&self, region: Option<&Region>) {
        self.surface.set_input_region(region.map(Region::as_proxy));
    }

    /// Makes what was asked and drawn happen.
    pub fn commit(&self) {
        self.surface.commit();
    }
}

impl Drop for LayerSurface {
    fn drop(&mut self) {
        // The role goes before what it was the role of.
        self.object.destroy();
        self.surface.destroy();
    }
}

/// Makes a program the one that the layer shell talks to: `delegate_layer_shell!(State, tag: Tag)`.
#[macro_export]
macro_rules! delegate_layer_shell {
    ($state:ty, tag: $tag:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1: ()
        ] => $crate::layer_shell::LayerShellEvents);
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::ZwlrLayerSurfaceV1: $crate::layer_shell::LayerData<$tag>
        ] => $crate::layer_shell::LayerShellEvents);
    };
}

/// What `delegate_layer_shell!` delegates to.
pub struct LayerShellEvents;

#[cfg(test)]
mod tests;
