// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! The program of the tests, and a compositor of the test to talk to.

use std::sync::mpsc::Receiver;

use wayland_client::globals::registry_queue_init;
use wayland_client::{Connection, EventQueue};
use wayland_protocols::xdg::shell::client::xdg_toplevel::State;

use crate::compositor::{CompositorHandler, CompositorState};
use crate::registry::Globals;
use crate::testing::output::{Control, Spec, Told, XdgAsked, start};
use crate::xdg_shell::{Configure, Toplevel, ToplevelHandler, XdgShellState};
use wayland_client::QueueHandle;
use wayland_client::protocol::wl_surface::WlSurface;

/// A program that keeps what it is told.
pub(super) struct App {
    pub(super) configured: Vec<(&'static str, Configure)>,
    pub(super) closed: Vec<&'static str>,
}

impl ToplevelHandler for App {
    type Tag = &'static str;

    fn configure(&mut self, tag: &&'static str, configure: Configure) {
        self.configured.push((tag, configure));
    }

    fn closed(&mut self, tag: &&'static str) {
        self.closed.push(tag);
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &WlSurface, _: i32) {}
    fn frame(&mut self, _: &WlSurface, _: u32) {}
}

impl Globals for App {
    fn global_added(
        &mut self,
        _: &wayland_client::protocol::wl_registry::WlRegistry,
        _: u32,
        _: &str,
        _: u32,
        _: &QueueHandle<Self>,
    ) {
    }

    fn global_removed(&mut self, _: u32, _: &QueueHandle<Self>) {}
}

crate::delegate_registry!(App);
crate::delegate_compositor!(App);
crate::delegate_xdg_shell!(App, tag: &'static str);

pub(super) struct Setup {
    pub(super) app: App,
    queue: EventQueue<App>,
    compositor: CompositorState,
    pub(super) shell: Option<XdgShellState>,
    pub(super) control: Control,
    pub(super) told: Receiver<Told>,
}

impl Setup {
    pub(super) fn roundtrip(&mut self) {
        for _ in 0..4 {
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }

    pub(super) fn window(&self, tag: &'static str) -> Toplevel {
        let handle = self.queue.handle();
        let surface = self.compositor.create_surface(&handle);
        self.shell.as_ref().unwrap().create(surface, tag, &handle)
    }

    /// What was asked of windows, and nothing else of what the compositor was told.
    pub(super) fn asked(&self) -> Vec<XdgAsked> {
        self.told
            .try_iter()
            .filter_map(|told| match told {
                Told::Xdg(asked) => Some(asked),
                _ => None,
            })
            .collect()
    }
}

pub(super) fn setup() -> Setup {
    let (socket, control, told) = start(vec![Spec::named("DP-1")]);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let compositor = CompositorState::bind(&globals, &handle).unwrap();
    let shell = XdgShellState::bind(&globals, &handle).unwrap();
    let mut setup = Setup {
        app: App {
            configured: Vec::new(),
            closed: Vec::new(),
        },
        queue,
        compositor,
        shell: Some(shell),
        control,
        told,
    };
    setup.roundtrip();
    setup
}

pub(super) fn states(of: &[State]) -> Vec<u32> {
    of.iter().map(|state| u32::from(*state)).collect()
}
