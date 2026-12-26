// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The layer shell of the compositor of the test: it makes layers of surfaces, tells the test what
//! was asked of them in order, and says `configure` and `closed` when the test tells it to.

use wayland_protocols_wlr::layer_shell::v1::server::{
    zwlr_layer_shell_v1::{self as shell, ZwlrLayerShellV1 as Shell},
    zwlr_layer_surface_v1::{self as layer, ZwlrLayerSurfaceV1 as Layer},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, WEnum};

use super::{Compositor, Told};

/// What was asked of a layer, in the order it was asked.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// It was made: at which layer (the number of the protocol), called what, and on a screen or not.
    Made {
        layer: u32,
        namespace: String,
        output: bool,
    },
    Size(u32, u32),
    /// The bits of the anchor.
    Anchor(u32),
    Margin(i32, i32, i32, i32),
    Zone(i32),
    /// The number of the protocol.
    Keyboard(u32),
    Layer(u32),
    /// The serial that was answered.
    Ack(u32),
    Destroyed,
}

fn number<T: Into<u32> + Copy>(value: WEnum<T>) -> u32 {
    match value {
        WEnum::Value(value) => value.into(),
        WEnum::Unknown(number) => number,
    }
}

impl GlobalDispatch<Shell, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<Shell>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<Shell, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Shell,
        request: shell::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            shell::Request::GetLayerSurface {
                id,
                output,
                layer,
                namespace,
                ..
            } => {
                state.layers.push(data.init(id, ()));
                let made = Asked::Made {
                    layer: number(layer),
                    namespace,
                    output: output.is_some(),
                };
                let _ = state.told.send(Told::Layer(made));
            }
            shell::Request::Destroy => {
                let _ = state.told.send(Told::LayerShellDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<Layer, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Layer,
        request: layer::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let asked = match request {
            layer::Request::SetSize { width, height } => Asked::Size(width, height),
            layer::Request::SetAnchor { anchor } => Asked::Anchor(number_bits(anchor)),
            layer::Request::SetMargin {
                top,
                right,
                bottom,
                left,
            } => Asked::Margin(top, right, bottom, left),
            layer::Request::SetExclusiveZone { zone } => Asked::Zone(zone),
            layer::Request::SetKeyboardInteractivity {
                keyboard_interactivity,
            } => Asked::Keyboard(number(keyboard_interactivity)),
            layer::Request::SetLayer { layer } => Asked::Layer(number(layer)),
            layer::Request::AckConfigure { serial } => Asked::Ack(serial),
            layer::Request::Destroy => Asked::Destroyed,
            _ => return,
        };
        let _ = state.told.send(Told::Layer(asked));
    }
}

fn number_bits(anchor: WEnum<layer::Anchor>) -> u32 {
    match anchor {
        WEnum::Value(anchor) => anchor.bits(),
        WEnum::Unknown(number) => number,
    }
}

impl Compositor {
    /// The layer (counting from 0 in the order they were made) is told how big it is to be.
    pub(super) fn layer_configure(&mut self, index: usize, width: u32, height: u32) {
        self.serial = self.serial.wrapping_add(1);
        if let Some(layer) = self.layers.get(index) {
            layer.configure(self.serial, width, height);
        }
    }

    pub(super) fn layer_close(&self, index: usize) {
        if let Some(layer) = self.layers.get(index) {
            layer.closed();
        }
    }
}
