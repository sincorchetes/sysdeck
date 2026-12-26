// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Álvaro Castillo

use std::os::fd::AsFd;
use std::sync::mpsc::Receiver;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_output::WlOutput,
    wl_registry::WlRegistry,
    wl_shm::{self, WlShm},
    wl_shm_pool::WlShmPool,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};

use super::*;
use crate::delegate_foreign_toplevel_list;
use crate::foreign_toplevel_list::{ForeignToplevelHandler, ForeignToplevelListState, Toplevel};
use crate::testing::image_copy_capture::{Of, Script, Told, start};

/// A program that keeps what it is told.
#[derive(Default)]
struct App {
    constraints: Vec<(&'static str, Constraints)>,
    stopped: Vec<&'static str>,
    toplevels: Vec<Toplevel>,
    ready: Vec<&'static str>,
    failed: Vec<(&'static str, FrameFailure)>,
}

impl ImageCopyCaptureHandler for App {
    type Tag = &'static str;

    fn constraints(&mut self, tag: &&'static str, constraints: Constraints) {
        self.constraints.push((tag, constraints));
    }

    fn stopped(&mut self, tag: &&'static str) {
        self.stopped.push(tag);
    }

    fn frame_ready(&mut self, tag: &&'static str) {
        self.ready.push(tag);
    }

    fn frame_failed(&mut self, tag: &&'static str, failure: FrameFailure) {
        self.failed.push((tag, failure));
    }
}

impl ForeignToplevelHandler for App {
    fn toplevel_added(&mut self, toplevel: &Toplevel) {
        self.toplevels.push(toplevel.clone());
    }
    fn title(&mut self, _: &Toplevel, _: String) {}
    fn app_id(&mut self, _: &Toplevel, _: String) {}
    fn identifier(&mut self, _: &Toplevel, _: String) {}
    fn closed(&mut self, _: &Toplevel) {}
}

crate::delegate_image_copy_capture!(App, tag: &'static str);
delegate_foreign_toplevel_list!(App);
wayland_client::delegate_noop!(App: ignore WlOutput);
wayland_client::delegate_noop!(App: ignore WlShm);
wayland_client::delegate_noop!(App: ignore WlShmPool);
wayland_client::delegate_noop!(App: ignore WlBuffer);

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
    state: Option<ImageCopyCaptureState>,
    output: WlOutput,
    shm: WlShm,
    _list: Option<ForeignToplevelListState>,
    told: Receiver<Told>,
}

impl Setup {
    /// A buffer of the size of the picture: the compositor of the test does not look into it.
    fn buffer(&self, width: i32, height: i32) -> WlBuffer {
        let (ours, _theirs) = std::os::unix::net::UnixStream::pair().unwrap();
        let handle = self.queue.handle();
        let size = width.saturating_mul(height).saturating_mul(4);
        let pool = self.shm.create_pool(ours.as_fd(), size, &handle, ());
        pool.create_buffer(
            0,
            width,
            height,
            width * 4,
            wl_shm::Format::Argb8888,
            &handle,
            (),
        )
    }

    fn state(&self) -> &ImageCopyCaptureState {
        self.state.as_ref().unwrap()
    }

    fn roundtrip(&mut self) {
        for _ in 0..3 {
            self.queue.roundtrip(&mut self.app).unwrap();
        }
    }

    fn told(&self) -> Vec<Told> {
        self.told.try_iter().collect()
    }

    fn session(&self, tag: &'static str, paint_cursors: bool) -> (Source, Session) {
        let handle = self.queue.handle();
        let source = self.state().source_of_output(&self.output, &handle);
        let session = self
            .state()
            .create_session(&source, paint_cursors, tag, &handle);
        (source, session)
    }
}

fn setup(script: Script) -> Setup {
    let windows = !script.no_windows;
    let (socket, told) = start(script);
    let connection = Connection::from_socket(socket).unwrap();
    let (globals, mut queue) = registry_queue_init::<App>(&connection).unwrap();
    let handle = queue.handle();
    let output: WlOutput = globals.bind(&handle, 1..=4, ()).unwrap();
    let shm: WlShm = globals.bind(&handle, 1..=1, ()).unwrap();
    let state = ImageCopyCaptureState::bind(&globals, &handle).unwrap();
    let list = windows.then(|| ForeignToplevelListState::bind(&globals, &handle).unwrap());
    let mut app = App::default();
    for _ in 0..3 {
        queue.roundtrip(&mut app).unwrap();
    }
    Setup {
        app,
        queue,
        state: Some(state),
        output,
        shm,
        _list: list,
        told,
    }
}

fn what_it_gives() -> Script {
    Script {
        size: (1920, 1080),
        device: Some(226),
        formats: vec![(0x3432_5258, vec![0, 7]), (0x3432_5241, vec![0])],
        ..Script::default()
    }
}

#[test]
fn a_session_of_a_screen_tells_what_it_can_give_once_it_is_all_said() {
    let mut setup = setup(what_it_gives());
    let _session = setup.session("screen", false);
    setup.roundtrip();
    assert_eq!(
        setup.app.constraints,
        [(
            "screen",
            Constraints {
                size: (1920, 1080),
                device: Some(226),
                formats: vec![
                    Format {
                        code: 0x3432_5258,
                        modifiers: vec![0, 7]
                    },
                    Format {
                        code: 0x3432_5241,
                        modifiers: vec![0]
                    },
                ],
            }
        )]
    );
    assert_eq!(setup.told(), [Told::Session(Of::Output, false)]);
}

#[test]
fn the_cursor_is_asked_for_only_when_it_is_wanted() {
    let mut setup = setup(what_it_gives());
    let _with = setup.session("a", true);
    setup.roundtrip();
    assert_eq!(setup.told(), [Told::Session(Of::Output, true)]);
}

#[test]
fn a_session_of_a_window_is_made_from_the_window_that_was_listed() {
    let mut setup = setup(what_it_gives());
    assert!(setup.state().has_windows());
    let handle = setup.queue.handle();
    let window = setup.app.toplevels[0].clone();
    let source = setup.state().source_of_window(&window, &handle).unwrap();
    let _session = setup
        .state()
        .create_session(&source, false, "window", &handle);
    setup.roundtrip();
    assert_eq!(
        setup.told(),
        [Told::Session(Of::Window("w1".into()), false)]
    );
    assert_eq!(setup.app.constraints.len(), 1);
}

#[test]
fn a_compositor_that_does_not_let_windows_be_seen_has_no_such_sources() {
    let setup = setup(Script {
        no_windows: true,
        ..what_it_gives()
    });
    assert!(!setup.state().has_windows());
}

#[test]
fn a_second_round_replaces_the_first_and_does_not_add_to_it() {
    let mut setup = setup(Script {
        then_resize: Some((1280, 720)),
        ..what_it_gives()
    });
    let _session = setup.session("screen", false);
    setup.roundtrip();
    let sizes: Vec<_> = setup.app.constraints.iter().map(|(_, c)| c.size).collect();
    assert_eq!(sizes, [(1920, 1080), (1280, 720)]);
    assert_eq!(setup.app.constraints[1].1.formats.len(), 2);
}

#[test]
fn a_session_that_stops_is_told_once_and_what_it_said_before_is_kept() {
    let mut setup = setup(Script {
        then_stop: true,
        ..what_it_gives()
    });
    let _session = setup.session("window", false);
    setup.roundtrip();
    assert_eq!(setup.app.stopped, ["window"]);
    assert_eq!(setup.app.constraints.len(), 1);
}

mod edges;

mod frames;
