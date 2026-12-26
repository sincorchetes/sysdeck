// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! Compositors of the test, for the programs that use this crate and want to try their own glue
//! with no real compositor: each answers over a socket pair, in a thread of this process, and tells
//! the test what it was asked. They are for tests only (feature `testing`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

pub mod activation;
pub mod data_control;
pub mod dmabuf;
pub mod foreign_toplevel_list;
pub mod idle_notify;
pub mod image_copy_capture;
pub mod output;
pub mod session_lock;
pub mod workspace;
