// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `wl_compositor`: the surfaces that a program draws on, their regions, the frame callbacks, and the
//! scale that a surface is to be drawn at (`docs/design/wayland-client.md`).
//!
//! A surface is a `WlSurface` of the library of Wayland, so a program uses it as it is used everywhere
//! (attach, damage, commit); what is added is what the compositor says of it, told to the handler.

mod events;

pub use events::{MOST_ENTERED, SurfaceData};

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::{
    wl_callback::WlCallback, wl_compositor::WlCompositor, wl_region::WlRegion,
    wl_surface::WlSurface,
};
use wayland_client::{Dispatch, QueueHandle};

/// The most the compositor is asked for is version 6, which says the scale that suits a surface.
const MOST_VERSION: u32 = 6;

/// The program that is told. All of it is about surfaces that this module made.
pub trait CompositorHandler: Sized {
    /// The scale that the surface is to be drawn at is now `factor`: it was drawn for another one.
    fn scale_factor_changed(&mut self, surface: &WlSurface, factor: i32);

    /// A frame that was asked for (`frame`) is a good time to draw the next, at `time`.
    fn frame(&mut self, surface: &WlSurface, time: u32);
}

/// The compositor of the display.
pub struct CompositorState {
    compositor: WlCompositor,
}

impl CompositorState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<WlCompositor, ()> + 'static,
    {
        Ok(Self {
            compositor: globals.bind(queue, 1..=MOST_VERSION, ())?,
        })
    }

    /// A surface, which is told what it is to be drawn as (`CompositorHandler`).
    pub fn create_surface<D>(&self, queue: &QueueHandle<D>) -> WlSurface
    where
        D: Dispatch<WlSurface, SurfaceData> + 'static,
    {
        self.compositor
            .create_surface(queue, SurfaceData::default())
    }

    /// A region, empty. Dropping it lets it go (a surface keeps what it was given).
    pub fn create_region<D>(&self, queue: &QueueHandle<D>) -> Region
    where
        D: Dispatch<WlRegion, ()> + 'static,
    {
        Region(self.compositor.create_region(queue, ()))
    }
}

/// A part of a surface, made of rectangles.
pub struct Region(WlRegion);

impl Region {
    /// Adds a rectangle: where it starts, and how wide and high it is.
    pub fn add(&self, x: i32, y: i32, width: i32, height: i32) {
        self.0.add(x, y, width, height);
    }

    /// The object of the protocol, to give to a surface.
    pub fn as_proxy(&self) -> &WlRegion {
        &self.0
    }
}

impl Drop for Region {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

/// Asks to be told when it is a good time to draw `surface` again (`CompositorHandler::frame`).
pub fn request_frame<D>(surface: &WlSurface, queue: &QueueHandle<D>)
where
    D: Dispatch<WlCallback, WlSurface> + 'static,
{
    surface.frame(queue, surface.clone());
}

/// Makes a program the one that `wl_compositor` talks to: `delegate_compositor!(State)`.
#[macro_export]
macro_rules! delegate_compositor {
    ($state:ty) => {
        $crate::delegate_compositor!(@one $state, wl_compositor::WlCompositor, ());
        $crate::delegate_compositor!(@one $state, wl_surface::WlSurface, $crate::compositor::SurfaceData);
        $crate::delegate_compositor!(@one $state, wl_region::WlRegion, ());
        $crate::delegate_compositor!(@one $state, wl_callback::WlCallback, $crate::reexports::wayland_client::protocol::wl_surface::WlSurface);
    };
    (@one $state:ty, $module:ident :: $interface:ident, $data:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::wayland_client::protocol::$module::$interface: $data
        ] => $crate::compositor::CompositorEvents);
    };
}

/// What `delegate_compositor!` delegates to.
pub struct CompositorEvents;

#[cfg(test)]
mod tests;
