// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

//! A compositor that has `ext-image-copy-capture-v1`, the sources of capture and a list of windows
//! (one, "w1"): it says what a session can give as the script tells, and tells the test what it was
//! asked.

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use wayland_protocols::ext::image_capture_source::v1::server::{
    ext_foreign_toplevel_image_capture_source_manager_v1::{
        self as window_sources, ExtForeignToplevelImageCaptureSourceManagerV1 as WindowSources,
    },
    ext_image_capture_source_v1::{self as source, ExtImageCaptureSourceV1 as Source},
    ext_output_image_capture_source_manager_v1::{
        self as output_sources, ExtOutputImageCaptureSourceManagerV1 as OutputSources,
    },
};
use wayland_protocols::ext::image_copy_capture::v1::server::{
    ext_image_copy_capture_manager_v1::{
        self as copy, ExtImageCopyCaptureManagerV1 as Copy, Options,
    },
    ext_image_copy_capture_session_v1::{self as session, ExtImageCopyCaptureSessionV1 as Session},
};
use wayland_server::protocol::wl_output::{self, WlOutput};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};

/// What every session of the compositor says it can give.
#[derive(Debug, Clone, Default)]
pub struct Script {
    pub size: (u32, u32),
    pub device: Option<u64>,
    pub formats: Vec<(u32, Vec<u64>)>,
    /// The compositor does not offer the sources of windows.
    pub no_windows: bool,
    /// After the first round it says a second one, with this size.
    pub then_resize: Option<(u32, u32)>,
    /// The session stops after it said what it can give.
    pub then_stop: bool,
    /// After it stopped it says `stopped` again, and a round of what it can give.
    pub after_stop: bool,
    /// It does not say the size of the picture, though it says that it is done.
    pub no_size: bool,
    /// Raw bytes for the device of a session, instead of eight: what is wrong is told as it is.
    pub device_bytes: Option<Vec<u8>>,
}

/// What a source is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Of {
    Output,
    Window(String),
}

/// What the test is told.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// A session was made: of what, and whether it paints the cursor.
    Session(Of, bool),
    SessionDestroyed,
    SourceDestroyed(Of),
    /// One of the three managers was let go.
    ManagerDestroyed,
}

struct Compositor {
    script: Script,
    told: Sender<Told>,
    /// Sessions to stop once the request that made them is over: the last event destroys the object,
    /// and one that was just made cannot be.
    later: Vec<Session>,
}

struct Kind(Of);

mod windows;
use windows::Window;

fn say(session: &Session, size: (u32, u32), script: &Script) {
    if !script.no_size {
        session.buffer_size(size.0, size.1);
    }
    if let Some(bytes) = &script.device_bytes {
        session.dmabuf_device(bytes.clone());
    } else if let Some(device) = script.device {
        session.dmabuf_device(device.to_ne_bytes().to_vec());
    }
    for (code, modifiers) in &script.formats {
        let bytes = modifiers.iter().flat_map(|m| m.to_ne_bytes()).collect();
        session.dmabuf_format(*code, bytes);
    }
    session.done();
}

macro_rules! offers {
    ($interface:ty, $version:expr) => {
        impl GlobalDispatch<$interface, ()> for Compositor {
            fn bind(
                _: &mut Self,
                _: &DisplayHandle,
                _: &Client,
                new: New<$interface>,
                _: &(),
                data: &mut DataInit<'_, Self>,
            ) {
                data.init(new, ());
            }
        }
    };
}
offers!(Copy, 1);
offers!(OutputSources, 1);
offers!(WindowSources, 1);
offers!(WlOutput, 4);

impl Dispatch<WlOutput, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: wl_output::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<OutputSources, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &OutputSources,
        request: output_sources::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            output_sources::Request::CreateSource { source, .. } => {
                data.init(source, Kind(Of::Output));
            }
            output_sources::Request::Destroy => {
                let _ = state.told.send(Told::ManagerDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<WindowSources, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WindowSources,
        request: window_sources::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        match request {
            window_sources::Request::CreateSource {
                source,
                toplevel_handle,
            } => {
                let identifier = toplevel_handle
                    .data::<Window>()
                    .map(|w| w.0.clone())
                    .unwrap_or_default();
                data.init(source, Kind(Of::Window(identifier)));
            }
            window_sources::Request::Destroy => {
                let _ = state.told.send(Told::ManagerDestroyed);
            }
            _ => {}
        }
    }
}

impl Dispatch<Source, Kind> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Source,
        request: source::Request,
        kind: &Kind,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, source::Request::Destroy) {
            let _ = state.told.send(Told::SourceDestroyed(kind.0.clone()));
        }
    }
}

impl Dispatch<Copy, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Copy,
        request: copy::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let copy::Request::CreateSession {
            session,
            source,
            options,
        } = request
        else {
            if matches!(request, copy::Request::Destroy) {
                let _ = state.told.send(Told::ManagerDestroyed);
            }
            return;
        };
        let of = source
            .data::<Kind>()
            .map(|kind| kind.0.clone())
            .unwrap_or(Of::Output);
        let paints =
            matches!(options, WEnum::Value(options) if options.contains(Options::PaintCursors));
        let made = data.init(session, ());
        say(&made, state.script.size, &state.script);
        if let Some(size) = state.script.then_resize {
            say(&made, size, &state.script);
        }
        if state.script.then_stop {
            state.later.push(made);
        }
        let _ = state.told.send(Told::Session(of, paints));
    }
}

impl Dispatch<Session, ()> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Session,
        request: session::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if matches!(request, session::Request::Destroy) {
            let _ = state.told.send(Told::SessionDestroyed);
        }
    }
}

struct NoData;
impl wayland_server::backend::ClientData for NoData {}

/// The client side of a connection to a compositor that follows `script`, and what it is asked.
pub fn start(script: Script) -> (UnixStream, Receiver<Told>) {
    let (client, server) = UnixStream::pair().unwrap();
    let mut display = Display::<Compositor>::new().unwrap();
    let mut handle = display.handle();
    handle.create_global::<Compositor, Copy, _>(1, ());
    handle.create_global::<Compositor, OutputSources, _>(1, ());
    if !script.no_windows {
        handle.create_global::<Compositor, WindowSources, _>(1, ());
        handle.create_global::<Compositor, windows::List, _>(1, ());
    }
    handle.create_global::<Compositor, WlOutput, _>(4, ());
    handle.insert_client(server, Arc::new(NoData)).unwrap();
    let (told, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let mut state = Compositor {
            script,
            told,
            later: Vec::new(),
        };
        loop {
            if display.dispatch_clients(&mut state).is_err() {
                return;
            }
            for made in state.later.drain(..) {
                made.stopped();
                if state.script.after_stop {
                    // What a compositor must not do: more after it said it stopped.
                    made.stopped();
                    say(&made, (1, 1), &state.script);
                }
            }
            let _ = display.flush_clients();
            std::thread::sleep(Duration::from_millis(2));
        }
    });
    (client, heard)
}
