// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The window base of the compositor of the test: it makes windows of surfaces, tells the test what
//! was asked of them in order, and says `configure`, `close` and `ping` when the test tells it to.

use wayland_protocols::xdg::shell::server::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New};

use super::{Compositor, Told};

/// What was asked of a window, in the order it was asked.
#[derive(Debug, PartialEq, Eq)]
pub enum XdgAsked {
    /// The `xdg_surface` and the toplevel were made.
    Made,
    Title(String),
    AppId(String),
    /// Fullscreen, on a screen or not.
    Fullscreen(bool),
    /// The serial that was answered.
    Ack(u32),
    /// The serial that the program answered to a ping.
    Pong(u32),
    ToplevelDestroyed,
    SurfaceDestroyed,
    BaseDestroyed,
}

impl GlobalDispatch<XdgWmBase, ()> for Compositor {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<XdgWmBase>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        state.bases.push(data.init(new, ()));
    }
}

impl Dispatch<XdgWmBase, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &XdgWmBase,
        request: xdg_wm_base::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let asked = match request {
            xdg_wm_base::Request::GetXdgSurface { id, .. } => {
                data.init(id, ());
                return;
            }
            xdg_wm_base::Request::Pong { serial } => XdgAsked::Pong(serial),
            xdg_wm_base::Request::Destroy => XdgAsked::BaseDestroyed,
            _ => return,
        };
        let _ = state.told.send(Told::Xdg(asked));
    }
}

impl Dispatch<XdgSurface, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        surface: &XdgSurface,
        request: xdg_surface::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let asked = match request {
            xdg_surface::Request::GetToplevel { id } => {
                state.toplevels.push((surface.clone(), data.init(id, ())));
                XdgAsked::Made
            }
            xdg_surface::Request::AckConfigure { serial } => XdgAsked::Ack(serial),
            xdg_surface::Request::Destroy => XdgAsked::SurfaceDestroyed,
            _ => return,
        };
        let _ = state.told.send(Told::Xdg(asked));
    }
}

impl Dispatch<XdgToplevel, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &XdgToplevel,
        request: xdg_toplevel::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let asked = match request {
            xdg_toplevel::Request::SetTitle { title } => XdgAsked::Title(title),
            xdg_toplevel::Request::SetAppId { app_id } => XdgAsked::AppId(app_id),
            xdg_toplevel::Request::SetFullscreen { output } => {
                XdgAsked::Fullscreen(output.is_some())
            }
            xdg_toplevel::Request::Destroy => XdgAsked::ToplevelDestroyed,
            _ => return,
        };
        let _ = state.told.send(Told::Xdg(asked));
    }
}

impl Compositor {
    /// The window (counting from 0 in the order they were made) is told its size and states, and
    /// then the serial that completes it.
    pub(super) fn xdg_configure(&mut self, index: usize, size: (i32, i32), states: &[u32]) {
        self.xdg_says(index, size, states);
        self.xdg_complete(index);
    }

    /// Only the toplevel of that window is told its size and states, with no serial after it.
    pub(super) fn xdg_says(&self, index: usize, size: (i32, i32), states: &[u32]) {
        if let Some((_, toplevel)) = self.toplevels.get(index) {
            let raw: Vec<u8> = states
                .iter()
                .flat_map(|state| state.to_ne_bytes())
                .collect();
            toplevel.configure(size.0, size.1, raw);
        }
    }

    /// Only the serial that completes what was said.
    pub(super) fn xdg_complete(&mut self, index: usize) {
        self.serial = self.serial.wrapping_add(1);
        if let Some((surface, _)) = self.toplevels.get(index) {
            surface.configure(self.serial);
        }
    }

    pub(super) fn xdg_close(&self, index: usize) {
        if let Some((_, toplevel)) = self.toplevels.get(index) {
            toplevel.close();
        }
    }

    pub(super) fn xdg_ping(&mut self, serial: u32) {
        for base in &self.bases {
            base.ping(serial);
        }
    }
}
