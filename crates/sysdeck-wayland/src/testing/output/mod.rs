// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor that has screens (`wl_output`) that come and go as the test says, and tells the test
//! which one the program let go.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use wayland_protocols_wlr::layer_shell::v1::server::{
    zwlr_layer_shell_v1::ZwlrLayerShellV1, zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
};
use wayland_server::backend::GlobalId;
use wayland_server::protocol::wl_callback::WlCallback;
use wayland_server::protocol::wl_compositor::WlCompositor;
use wayland_server::protocol::wl_output::{self, Mode, Subpixel, Transform, WlOutput};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
};

/// A screen of the compositor of the test.
#[derive(Debug, Clone)]
pub struct Spec {
    pub name: String,
    pub description: String,
    pub make: String,
    pub model: String,
    pub scale: i32,
    pub position: (i32, i32),
    pub millimeters: (i32, i32),
    /// The version of `wl_output` that the compositor offers.
    pub version: u32,
    /// Every mode it says, with whether it is the current one.
    pub modes: Vec<(i32, i32, i32, bool)>,
}

impl Spec {
    /// A screen of this name with a mode of 1920 by 1080.
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            description: format!("the screen {name}"),
            make: "make".to_owned(),
            model: "model".to_owned(),
            scale: 1,
            position: (0, 0),
            millimeters: (600, 340),
            version: 4,
            modes: vec![(1920, 1080, 60_000, true)],
        }
    }
}

/// What the test asks of the compositor while it runs.
#[derive(Debug)]
pub enum Command {
    /// A screen is plugged in.
    Add(Spec),
    /// The screen that was added in this place (counting from 0) is plugged out.
    Remove(usize),
    /// That surface (counting from 0) enters that screen, or leaves it.
    Enter(usize, usize),
    Leave(usize, usize),
    /// The compositor says that this is the scale that suits that surface (version 6).
    Prefer(usize, i32),
    /// The frame callbacks of that surface are answered, at this time.
    FrameDone(usize, u32),
    /// That layer (counting from 0) is told how big it is to be; and that layer is closed.
    Configure(usize, u32, u32),
    Close(usize),
    /// That screen is of another scale.
    Rescale(usize, i32),
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// The program let a screen go (`release`): its name.
    Released(String),
    /// A surface was told to be drawn at this scale of buffer.
    BufferScale(i32),
    /// A region was given this rectangle, and was let go.
    RegionAdded(i32, i32, i32, i32),
    RegionDestroyed,
    /// What was asked of a layer.
    Layer(layer::Asked),
    /// The layer shell itself was let go.
    LayerShellDestroyed,
    /// A surface was committed, or let go.
    Committed,
    /// A surface was given an input region (or the whole of it again).
    InputRegion(bool),
    SurfaceDestroyed,
}

/// How the test talks to the compositor.
pub struct Control(Sender<Command>);

impl Control {
    pub fn send(&self, command: Command) {
        self.0.send(command).unwrap();
    }
}

struct Compositor {
    told: Sender<Told>,
    specs: Vec<Spec>,
    ids: Vec<Option<GlobalId>>,
    bound: Vec<(usize, WlOutput)>,
    surfaces: Vec<WlSurface>,
    callbacks: Vec<(WlSurface, WlCallback)>,
    layers: Vec<ZwlrLayerSurfaceV1>,
    serial: u32,
}

mod layer;
mod surfaces;

pub use layer::Asked;

struct Named(String);

impl GlobalDispatch<WlOutput, usize> for Compositor {
    fn bind(
        state: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<WlOutput>,
        index: &usize,
        data: &mut DataInit<'_, Self>,
    ) {
        let Some(spec) = state.specs.get(*index) else {
            return;
        };
        let output = data.init(new, Named(spec.name.clone()));
        output.geometry(
            spec.position.0,
            spec.position.1,
            spec.millimeters.0,
            spec.millimeters.1,
            Subpixel::Unknown,
            spec.make.clone(),
            spec.model.clone(),
            Transform::Normal,
        );
        for (width, height, refresh, current) in &spec.modes {
            let flags = if *current {
                Mode::Current
            } else {
                Mode::Preferred
            };
            output.mode(flags, *width, *height, *refresh);
        }
        output.scale(spec.scale);
        if output.version() >= 4 {
            output.name(spec.name.clone());
            output.description(spec.description.clone());
        }
        output.done();
        state.bound.push((*index, output));
    }
}

impl Dispatch<WlOutput, Named> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WlOutput,
        request: wl_output::Request,
        named: &Named,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, wl_output::Request::Release) {
            let _ = state.told.send(Told::Released(named.0.clone()));
        }
    }
}

struct NoData;
impl wayland_server::backend::ClientData for NoData {}

fn add(state: &mut Compositor, handle: &DisplayHandle, spec: Spec) {
    let index = state.specs.len();
    state.specs.push(spec);
    let version = state.specs[index].version;
    let id = handle.create_global::<Compositor, WlOutput, usize>(version, index);
    state.ids.push(Some(id));
}

/// The client side of a connection to a compositor that has these screens, how to move them, and
/// what it is told.
pub fn start(screens: Vec<Spec>) -> (UnixStream, Control, Receiver<Told>) {
    start_at(screens, 6)
}

/// The same, with `wl_compositor` at this version (5 has no preferred scale of the buffer).
pub fn start_at(screens: Vec<Spec>, compositor: u32) -> (UnixStream, Control, Receiver<Told>) {
    let (client, server) = UnixStream::pair().unwrap();
    let mut display = Display::<Compositor>::new().unwrap();
    let handle = display.handle();
    handle.create_global::<Compositor, WlCompositor, _>(compositor, ());
    handle.create_global::<Compositor, ZwlrLayerShellV1, _>(4, ());
    let mut state = {
        let (told, _) = mpsc::channel();
        Compositor {
            told,
            specs: Vec::new(),
            ids: Vec::new(),
            bound: Vec::new(),
            surfaces: Vec::new(),
            callbacks: Vec::new(),
            layers: Vec::new(),
            serial: 0,
        }
    };
    let (told, heard) = mpsc::channel();
    state.told = told;
    for spec in screens {
        add(&mut state, &handle, spec);
    }
    handle
        .clone()
        .insert_client(server, Arc::new(NoData))
        .unwrap();
    let (commands, received) = mpsc::channel();
    std::thread::spawn(move || {
        loop {
            while let Ok(command) = received.try_recv() {
                apply(&mut state, &handle, command);
            }
            if display.dispatch_clients(&mut state).is_err() {
                return;
            }
            let _ = display.flush_clients();
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    (client, Control(commands), heard)
}

fn apply(state: &mut Compositor, handle: &DisplayHandle, command: Command) {
    match command {
        Command::Add(spec) => add(state, handle, spec),
        Command::Configure(layer, width, height) => state.layer_configure(layer, width, height),
        Command::Close(layer) => state.layer_close(layer),
        Command::Enter(surface, output) => state.surface_enters(surface, output, true),
        Command::Leave(surface, output) => state.surface_enters(surface, output, false),
        Command::Prefer(surface, scale) => state.surface_prefers(surface, scale),
        Command::FrameDone(surface, time) => state.frame_is_done(surface, time),
        Command::Remove(index) => {
            if let Some(id) = state.ids.get_mut(index).and_then(Option::take) {
                handle.remove_global::<Compositor>(id);
            }
        }
        Command::Rescale(index, scale) => {
            for (of, output) in &state.bound {
                if *of == index {
                    output.scale(scale);
                    output.done();
                }
            }
        }
    }
}
