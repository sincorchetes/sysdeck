// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! What the compositor says of a window, turned into what the program is told.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, State, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};

use super::{Configure, ToplevelHandler, XdgShellEvents};

/// The most that a side of a window is told to be: more is not a screen, and a program that draws
/// what it is told would ask for more memory than there is.
pub const MOST_SIZE: u32 = 16_384;

/// The most states of a window that are read from one `configure`: the protocol has a dozen.
const MOST_STATES: usize = 32;

/// What the toplevel said, until the surface says that the `configure` is complete.
#[derive(Default)]
struct Pending {
    size: (u32, u32),
    fullscreen: bool,
    activated: bool,
}

struct Shared<T> {
    tag: T,
    pending: Mutex<Pending>,
    closed: AtomicBool,
}

/// The user data of a window, of its `xdg_surface` and of its toplevel: its tag, what was said
/// and not yet completed, and whether it was closed.
pub struct ToplevelData<T>(Arc<Shared<T>>);

impl<T> ToplevelData<T> {
    pub(super) fn new(tag: T) -> Self {
        Self(Arc::new(Shared {
            tag,
            pending: Mutex::new(Pending::default()),
            closed: AtomicBool::new(false),
        }))
    }

    pub(super) fn clone_shared(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

/// The states in the array of a `configure`, each a number of four bytes: `(fullscreen, activated)`.
fn states(raw: &[u8]) -> (bool, bool) {
    let mut found = (false, false);
    let (numbers, _) = raw.as_chunks::<4>();
    for bytes in numbers.iter().take(MOST_STATES) {
        match State::try_from(u32::from_ne_bytes(*bytes)) {
            Ok(State::Fullscreen) => found.0 = true,
            Ok(State::Activated) => found.1 = true,
            _ => {}
        }
    }
    found
}

/// A side as the compositor said it: a negative one is not a size, and `0` is left to the program.
fn side(said: i32) -> u32 {
    u32::try_from(said).unwrap_or(0).min(MOST_SIZE)
}

impl<D> Dispatch<XdgToplevel, ToplevelData<D::Tag>, D> for XdgShellEvents
where
    D: Dispatch<XdgToplevel, ToplevelData<D::Tag>> + ToplevelHandler,
{
    fn event(
        state: &mut D,
        _: &XdgToplevel,
        event: xdg_toplevel::Event,
        data: &ToplevelData<D::Tag>,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        use xdg_toplevel::Event;
        let shared = &data.0;
        // What a window says after it was closed is not looked at.
        if shared.closed.load(Ordering::Acquire) {
            return;
        }
        match event {
            Event::Configure {
                width,
                height,
                states: raw,
            } => {
                let (fullscreen, activated) = states(&raw);
                *shared
                    .pending
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Pending {
                    size: (side(width), side(height)),
                    fullscreen,
                    activated,
                };
            }
            Event::Close if !shared.closed.swap(true, Ordering::AcqRel) => {
                state.closed(&shared.tag);
            }
            _ => {}
        }
    }
}

impl<D> Dispatch<XdgSurface, ToplevelData<D::Tag>, D> for XdgShellEvents
where
    D: Dispatch<XdgSurface, ToplevelData<D::Tag>> + ToplevelHandler,
{
    fn event(
        state: &mut D,
        shell: &XdgSurface,
        event: xdg_surface::Event,
        data: &ToplevelData<D::Tag>,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        let shared = &data.0;
        if shared.closed.load(Ordering::Acquire) {
            return;
        }
        let xdg_surface::Event::Configure { serial } = event else {
            return;
        };
        // Answered before the program is told, so that what it draws and commits next is of this
        // configure.
        shell.ack_configure(serial);
        let Pending {
            size,
            fullscreen,
            activated,
        } = std::mem::take(
            &mut *shared
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        state.configure(
            &shared.tag,
            Configure {
                size,
                fullscreen,
                activated,
            },
        );
    }
}

impl<D> Dispatch<XdgWmBase, (), D> for XdgShellEvents
where
    D: Dispatch<XdgWmBase, ()>,
{
    fn event(
        _: &mut D,
        base: &XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            base.pong(serial);
        }
    }
}
