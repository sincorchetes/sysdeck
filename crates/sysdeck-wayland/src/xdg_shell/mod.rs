// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! `xdg-shell`: the window of a program (`docs/design/wayland-client.md`), the only role that the
//! kiosk of the login screen offers (`docs/design/kiosk.md`, "The globals").
//!
//! The order that the protocol asks for is kept here, so a program cannot get it wrong: the window
//! is made from a surface that has no buffer yet; what the compositor says (`configure`) is answered
//! (`ack_configure`) before the program is told, and the program is told once for the pair of events
//! that make a configure (the size and states of the toplevel, then the serial of the surface); the
//! compositor's `ping` is answered; and what was made is let go in the order the protocol needs:
//! the toplevel, then the `xdg_surface`, then the surface they were made on.

mod events;

pub use events::{MOST_SIZE, ToplevelData};

use wayland_client::globals::{BindError, GlobalList};
use wayland_client::protocol::{wl_output::WlOutput, wl_surface::WlSurface};
use wayland_client::{Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel, xdg_wm_base::XdgWmBase,
};

/// The longest title or application id that is sent: a protocol message is small, and the name of
/// a window is not a document.
pub const MOST_TEXT: usize = 256;

/// What the compositor said of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Configure {
    /// Pixels, width and height; `0` in one of them is the compositor leaving it to the program.
    pub size: (u32, u32),
    /// The window fills the screen.
    pub fullscreen: bool,
    /// The window has the focus.
    pub activated: bool,
}

/// The program that is told. `Tag` is what it calls a window by: it comes back with each answer, so
/// no table of objects is needed.
pub trait ToplevelHandler: Sized {
    type Tag: Send + Sync + 'static;

    /// The compositor says what the window is to be. It was already answered (`ack_configure`): the
    /// program draws and commits. It is told each time the compositor says it.
    fn configure(&mut self, tag: &Self::Tag, configure: Configure);

    /// The user or the compositor asked the window to close. It is told once; nothing more is told of it.
    fn closed(&mut self, tag: &Self::Tag);
}

/// The window base of the compositor.
pub struct XdgShellState {
    base: XdgWmBase,
}

impl XdgShellState {
    pub fn bind<D>(globals: &GlobalList, queue: &QueueHandle<D>) -> Result<Self, BindError>
    where
        D: Dispatch<XdgWmBase, ()> + 'static,
    {
        Ok(Self {
            base: globals.bind(queue, 1..=6, ())?,
        })
    }

    /// A window made of `surface` (which has no buffer yet). **The window owns the surface**: all of
    /// it is destroyed when it is dropped, in the order the protocol needs. The first `commit` asks
    /// the compositor for its first `configure`.
    pub fn create<D>(&self, surface: WlSurface, tag: D::Tag, queue: &QueueHandle<D>) -> Toplevel
    where
        D: ToplevelHandler
            + Dispatch<XdgSurface, ToplevelData<D::Tag>>
            + Dispatch<XdgToplevel, ToplevelData<D::Tag>>
            + 'static,
    {
        let data = ToplevelData::new(tag);
        let shell = self
            .base
            .get_xdg_surface(&surface, queue, data.clone_shared());
        let object = shell.get_toplevel(queue, data);
        Toplevel {
            object,
            shell,
            surface,
        }
    }
}

impl Drop for XdgShellState {
    fn drop(&mut self) {
        self.base.destroy();
    }
}

/// A window. Dropping it takes it down.
pub struct Toplevel {
    object: XdgToplevel,
    shell: XdgSurface,
    surface: WlSurface,
}

impl Toplevel {
    /// The surface that is drawn on: attach and damage it, then `commit`.
    pub fn wl_surface(&self) -> &WlSurface {
        &self.surface
    }

    pub fn set_title(&self, title: &str) {
        self.object.set_title(cut(title));
    }

    pub fn set_app_id(&self, app_id: &str) {
        self.object.set_app_id(cut(app_id));
    }

    /// Asks to fill the screen `output`, or the one the compositor chooses.
    pub fn set_fullscreen(&self, output: Option<&WlOutput>) {
        self.object.set_fullscreen(output);
    }

    /// Makes what was asked and drawn happen.
    pub fn commit(&self) {
        self.surface.commit();
    }
}

/// At most `MOST_TEXT` bytes, cut where a character ends.
fn cut(text: &str) -> String {
    let end = (0..=MOST_TEXT.min(text.len()))
        .rev()
        .find(|at| text.is_char_boundary(*at))
        .unwrap_or(0);
    text.get(..end).unwrap_or_default().to_owned()
}

impl Drop for Toplevel {
    fn drop(&mut self) {
        // The role goes before what it was the role of.
        self.object.destroy();
        self.shell.destroy();
        self.surface.destroy();
    }
}

/// Makes a program the one that the window base talks to: `delegate_xdg_shell!(State, tag: Tag)`.
#[macro_export]
macro_rules! delegate_xdg_shell {
    ($state:ty, tag: $tag:ty) => {
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::xdg::shell::client::xdg_wm_base::XdgWmBase: ()
        ] => $crate::xdg_shell::XdgShellEvents);
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::xdg::shell::client::xdg_surface::XdgSurface: $crate::xdg_shell::ToplevelData<$tag>
        ] => $crate::xdg_shell::XdgShellEvents);
        $crate::reexports::wayland_client::delegate_dispatch!($state: [
            $crate::reexports::protocols::xdg::shell::client::xdg_toplevel::XdgToplevel: $crate::xdg_shell::ToplevelData<$tag>
        ] => $crate::xdg_shell::XdgShellEvents);
    };
}

/// What `delegate_xdg_shell!` delegates to.
pub struct XdgShellEvents;

#[cfg(test)]
mod tests;
