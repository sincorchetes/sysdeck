// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The surfaces of the compositor of the test: it makes them, regions and frame callbacks, and says
//! what the test tells it to say of them.

use wayland_server::protocol::{
    wl_callback::WlCallback,
    wl_compositor::{self, WlCompositor},
    wl_region::{self, WlRegion},
    wl_surface::{self, WlSurface},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

use super::{Compositor, Told};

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
        state: &mut Self,
        _: &Client,
        _: &WlCompositor,
        request: wl_compositor::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_compositor::Request::CreateSurface { id } => {
                state.surfaces.push(data.init(id, ()));
            }
            wl_compositor::Request::CreateRegion { id } => {
                data.init(id, ());
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSurface, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        surface: &WlSurface,
        request: wl_surface::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_surface::Request::Frame { callback } => {
                state
                    .callbacks
                    .push((surface.clone(), data.init(callback, ())));
            }
            wl_surface::Request::SetBufferScale { scale } => {
                let _ = state.told.send(Told::BufferScale(scale));
            }
            wl_surface::Request::Attach { buffer, .. } => {
                let placed = buffer
                    .as_ref()
                    .and_then(|buffer| buffer.data::<super::shm::Placed>());
                let _ = state
                    .told
                    .send(Told::Attached(placed.map_or(-1, |placed| placed.offset)));
                // What the compositor sees in the buffer as it is attached.
                if let Some(placed) = placed {
                    let _ = state.told.send(Told::Seen(placed.made()));
                }
            }
            wl_surface::Request::DamageBuffer {
                x,
                y,
                width,
                height,
            } => {
                let _ = state.told.send(Told::Damaged(x, y, width, height));
            }
            wl_surface::Request::Commit => {
                let _ = state.told.send(Told::Committed);
            }
            wl_surface::Request::SetInputRegion { region } => {
                let _ = state.told.send(Told::InputRegion(region.is_some()));
            }
            wl_surface::Request::Destroy => {
                state.surfaces.retain(|known| known != surface);
                let _ = state.told.send(Told::SurfaceDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlRegion, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlRegion,
        request: wl_region::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            wl_region::Request::Add {
                x,
                y,
                width,
                height,
            } => {
                let _ = state.told.send(Told::RegionAdded(x, y, width, height));
            }
            wl_region::Request::Destroy => {
                let _ = state.told.send(Told::RegionDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlCallback, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlCallback,
        _: wayland_server::protocol::wl_callback::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

/// What the test says of a surface (counting from 0 in the order they were made).
impl Compositor {
    pub(super) fn surface_enters(&self, surface: usize, output: usize, enters: bool) {
        let (Some(surface), Some((_, output))) = (
            self.surfaces.get(surface),
            self.bound.iter().find(|(of, _)| *of == output),
        ) else {
            return;
        };
        if enters {
            surface.enter(output);
        } else {
            surface.leave(output);
        }
    }

    pub(super) fn surface_prefers(&self, surface: usize, scale: i32) {
        if let Some(surface) = self.surfaces.get(surface)
            && surface.version() >= 6
        {
            surface.preferred_buffer_scale(scale);
        }
    }

    pub(super) fn frame_is_done(&mut self, surface: usize, time: u32) {
        let Some(surface) = self.surfaces.get(surface).cloned() else {
            return;
        };
        for (_, callback) in self.callbacks.iter().filter(|(of, _)| *of == surface) {
            callback.done(time);
        }
        self.callbacks.retain(|(of, _)| *of != surface);
    }
}
