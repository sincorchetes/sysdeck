//! A commit that is held because its program named a time (`commit-timing`) must still make
//! the screen draw a frame, which is what lets it go.
//!
//! The EGL of NVIDIA names the next refresh as the time of each picture, right after the frame
//! before was shown. Such a commit is held and makes no damage, and it was let go only when a
//! frame went out: with none on the way, nothing drew again and the program waited for a
//! frame that nobody asked for until a key or the pointer made the screen change. Here a
//! program does what it does against a compositor with no screen, and what is looked at is
//! whether a frame was asked for.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing
)]

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use sysdeck_compositor::reexports::calloop::EventLoop;
use sysdeck_compositor::reexports::wayland_server::Display;
use sysdeck_compositor::utils::{Clock, Monotonic};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::commit_timing::v1::client::wp_commit_timer_v1::WpCommitTimerV1;
use wayland_protocols::wp::commit_timing::v1::client::wp_commit_timing_manager_v1::WpCommitTimingManagerV1;

use crate::app::App;
use crate::client::ClientState;
use crate::state::State;
use crate::sync::ExplicitSync;

/// The program: it only asks, and what the compositor answers is of no use to it.
struct Program;

impl Dispatch<WlRegistry, GlobalListContents> for Program {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Program: ignore WlCompositor);
delegate_noop!(Program: ignore WlSurface);
delegate_noop!(Program: ignore WpCommitTimingManagerV1);
delegate_noop!(Program: ignore WpCommitTimerV1);

/// A surface with a commit, that names `time` (on the monotonic clock) as the moment it is
/// to be shown if there is one. It tells `done` once the compositor has handled the commit.
fn program(stream: UnixStream, time: Option<Duration>, done: &AtomicBool) {
    let connection = Connection::from_socket(stream).unwrap();
    let (globals, mut queue) = registry_queue_init::<Program>(&connection).unwrap();
    let handle = queue.handle();
    let compositor: WlCompositor = globals.bind(&handle, 1..=4, ()).unwrap();
    let surface = compositor.create_surface(&handle, ());
    if let Some(time) = time {
        let timing: WpCommitTimingManagerV1 = globals.bind(&handle, 1..=1, ()).unwrap();
        let timer = timing.get_timer(&surface, &handle, ());
        let seconds = time.as_secs();
        timer.set_timestamp(
            (seconds >> 32) as u32,
            (seconds & 0xffff_ffff) as u32,
            time.subsec_nanos(),
        );
    }
    surface.commit();
    // The compositor has handled the commit by the time it answers.
    queue.roundtrip(&mut Program).unwrap();
    done.store(true, Ordering::SeqCst);
}

/// Whether the compositor asked for a frame because of one commit of a program that names
/// `time` for it, or none.
fn asked_for_a_frame(time: Option<Duration>) -> bool {
    let events: EventLoop<'static, App> = EventLoop::try_new().unwrap();
    let mut display: Display<State> = Display::new().unwrap();
    let sync = ExplicitSync::new(events.handle());
    let mut state = State::new(
        &display.handle(),
        events.get_signal(),
        "unused".into(),
        sync,
        events.handle(),
    )
    .unwrap();
    state.offer_commit_timing();
    let (ours, theirs) = UnixStream::pair().unwrap();
    display
        .handle()
        .insert_client(ours, Arc::new(ClientState::default()))
        .unwrap();
    state.needs_redraw = false;

    let done = Arc::new(AtomicBool::new(false));
    let finished = done.clone();
    let program = thread::spawn(move || program(theirs, time, &finished));
    let started = Instant::now();
    while !done.load(Ordering::SeqCst) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the program did not finish"
        );
        display.dispatch_clients(&mut state).unwrap();
        display.flush_clients().unwrap();
        thread::sleep(Duration::from_millis(1));
    }
    program.join().unwrap();
    state.needs_redraw
}

fn an_hour_from_now() -> Duration {
    Duration::from(Clock::<Monotonic>::new().now()) + Duration::from_secs(3600)
}

#[test]
fn a_commit_that_is_let_through_asks_for_a_frame() {
    assert!(asked_for_a_frame(None));
}

#[test]
fn a_commit_that_is_held_for_its_time_asks_for_a_frame_too() {
    assert!(asked_for_a_frame(Some(an_hour_from_now())));
}
