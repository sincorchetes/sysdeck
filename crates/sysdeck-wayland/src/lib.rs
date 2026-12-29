// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The client side of the Wayland protocols that the programs of sysdeck use, written for them from
//! the XML of each protocol (`docs/design/wayland-client.md`).
//!
//! What it promises, and what the programs rely on:
//!
//! - **What the compositor sends is bounded** before it is kept: the names, the lists and the text of an
//!   event have a limit, and what is not understood is left out, never a panic.
//! - **The handlers get typed values**, already checked, not the objects of the protocol.
//! - **What a module creates it destroys**: dropping the handle of a protocol object sends its
//!   destructor, so the compositor keeps nothing for a program that is gone.

#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

pub mod activation;
pub mod color;
pub mod compositor;
pub mod data_control;
pub mod dmabuf;
pub mod foreign_toplevel_list;
pub mod idle_notify;
pub mod image_copy_capture;
pub mod layer_shell;
pub mod output;
mod places;
pub mod registry;
pub mod seat;
pub mod session_lock;
pub mod shm;
mod text;
pub mod workspace;
pub mod xdg_shell;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

/// The crates of Wayland (and of the event loop) that the macros of this one name or that a client runs on, so that a program does not need them to use
/// them.
pub mod reexports {
    pub use calloop;
    pub use calloop_wayland_source;
    pub use wayland_client;
    pub use wayland_protocols as protocols;
    pub use wayland_protocols_wlr as protocols_wlr;
}
