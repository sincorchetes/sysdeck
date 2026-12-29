// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor that has screens (`wl_output`) that come and go as the test says, and tells the test
//! which one the program let go.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use wayland_protocols::xdg::shell::server::{
    xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel, xdg_wm_base::XdgWmBase,
};
use wayland_protocols_wlr::layer_shell::v1::server::{
    zwlr_layer_shell_v1::ZwlrLayerShellV1, zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
};
use wayland_server::backend::GlobalId;
use wayland_server::protocol::wl_buffer::WlBuffer;
use wayland_server::protocol::wl_callback::WlCallback;
use wayland_server::protocol::wl_compositor::WlCompositor;
use wayland_server::protocol::wl_keyboard::WlKeyboard;
use wayland_server::protocol::wl_output::{self, Mode, Subpixel, Transform, WlOutput};
use wayland_server::protocol::wl_pointer::WlPointer;
use wayland_server::protocol::wl_seat::{self, WlSeat};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
};

struct Compositor {
    told: Sender<Told>,
    specs: Vec<Spec>,
    ids: Vec<Option<GlobalId>>,
    bound: Vec<(usize, WlOutput)>,
    surfaces: Vec<WlSurface>,
    callbacks: Vec<(WlSurface, WlCallback)>,
    layers: Vec<ZwlrLayerSurfaceV1>,
    bases: Vec<XdgWmBase>,
    toplevels: Vec<(XdgSurface, XdgToplevel)>,
    buffers: Vec<WlBuffer>,
    seats: Vec<(usize, WlSeat)>,
    seat_ids: Vec<Option<GlobalId>>,
    capabilities: wl_seat::Capability,
    pointers: Vec<WlPointer>,
    keyboards: Vec<WlKeyboard>,
    focus: Option<WlSurface>,
    serial: u32,
}

mod layer;
mod script;
mod seat;
mod shm;
mod surfaces;
mod xdg;

pub use layer::Asked;
pub use script::{Command, Control, Spec, Told};
pub use seat::{KeyMove, Move};
pub use shm::Made;
pub use xdg::XdgAsked;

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
    handle.set_default_max_buffer_size(crate::testing::ROOM);
    handle.create_global::<Compositor, WlCompositor, _>(compositor, ());
    handle.create_global::<Compositor, ZwlrLayerShellV1, _>(4, ());
    handle.create_global::<Compositor, XdgWmBase, _>(6, ());
    handle.create_global::<Compositor, wayland_server::protocol::wl_shm::WlShm, _>(1, ());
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
            bases: Vec::new(),
            toplevels: Vec::new(),
            buffers: Vec::new(),
            seats: Vec::new(),
            seat_ids: Vec::new(),
            capabilities: wl_seat::Capability::empty(),
            pointers: Vec::new(),
            keyboards: Vec::new(),
            focus: None,
            serial: 0,
        }
    };
    let (told, heard) = mpsc::channel();
    state.told = told;
    state.add_seat(&handle, 7);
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
        Command::XdgConfigure(window, size, states) => {
            state.xdg_configure(window, size, &states);
        }
        Command::XdgSays(window, size, states) => state.xdg_says(window, size, &states),
        Command::XdgComplete(window) => state.xdg_complete(window),
        Command::XdgClose(window) => state.xdg_close(window),
        Command::XdgPing(serial) => state.xdg_ping(serial),
        Command::Release(buffer) => state.buffer_released(buffer),
        Command::AddSeat(version) => state.add_seat(handle, version),
        Command::RemoveSeat(index) => state.remove_seat(handle, index),
        Command::SeatsCan(bits) => state.seats_can(bits),
        Command::Pointer(movement) => state.pointers_do(movement),
        Command::Keyboard(movement) => state.keyboards_do(movement),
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
