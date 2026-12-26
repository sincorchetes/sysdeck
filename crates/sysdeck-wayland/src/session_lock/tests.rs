// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::sync::mpsc::Receiver;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_compositor::WlCompositor, wl_registry::WlRegistry};
use wayland_client::{Connection, EventQueue};

use super::*;
use crate::testing::session_lock::{Reply, Script, Told, start};

mod lock;
mod surfaces;

/// A program that keeps what it is told, in order.
#[derive(Default)]
struct App {
    heard: Vec<String>,
}

impl SessionLockHandler for App {
    type Tag = &'static str;

    fn locked(&mut self, tag: &&'static str) {
        self.heard.push(format!("locked {tag}"));
    }

    fn finished(&mut self, tag: &&'static str) {
        self.heard.push(format!("finished {tag}"));
    }

    fn configure(&mut self, tag: &&'static str, configure: Configure) {
        let (width, height) = configure.size;
        self.heard.push(format!("configure {tag} {width}x{height}"));
    }
}

crate::delegate_session_lock!(App, tag: &'static str);
wayland_client::delegate_noop!(App: ignore WlOutput);
wayland_client::delegate_noop!(App: ignore WlCompositor);
wayland_client::delegate_noop!(App: ignore WlSurface);

impl Dispatch<WlRegistry, GlobalListContents> for App {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

struct Setup {
    app: App,
    queue: EventQueue<App>,
    state: Option<SessionLockState>,
    compositor: WlCompositor,
    output: WlOutput,
    outputs: wayland_client::globals::GlobalList,
    told: Receiver<Told>,
}

fn setup(reply: Reply, configures: &[(u32, u32)]) -> Setup {
    let script = Script {
        reply,
        configures: configures.to_vec(),
    };
    let (socket, told) = start(script);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let compositor: WlCompositor = globals.bind(&handle, 1..=1, ()).unwrap();
    let output: WlOutput = globals.bind(&handle, 4..=4, ()).unwrap();
    let state = SessionLockState::bind(&globals, &handle).unwrap();
    Setup {
        app: App::default(),
        queue,
        state: Some(state),
        compositor,
        output,
        outputs: globals,
        told,
    }
}

impl Setup {
    fn lock(&self) -> SessionLock {
        let handle = self.queue.handle();
        self.state.as_ref().unwrap().lock("lock", &handle)
    }

    /// Another proxy of the output, which is another object for the compositor.
    fn another_output(&self) -> WlOutput {
        self.outputs.bind(&self.queue.handle(), 4..=4, ()).unwrap()
    }

    fn surface(
        &self,
        lock: &SessionLock,
        output: &WlOutput,
        tag: &'static str,
    ) -> Result<LockSurface, Refused> {
        let handle = self.queue.handle();
        let surface = self.compositor.create_surface(&handle, ());
        lock.create_surface(surface, output, tag, &handle)
    }

    fn roundtrip(&mut self) {
        for _ in 0..3 {
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }

    fn told(&self) -> Vec<Told> {
        self.told.try_iter().collect()
    }
}
