//! A program that presents with `fifo` (the Vulkan of Mesa does, in its FIFO mode) commits its
//! next picture at once, to wait for the barrier of the one before. That commit is held and
//! makes no damage, so the draw it asks for finds nothing new. The picture before had its turn
//! by then, and the barrier must be let go at once: it used to be let go only when the frames
//! were next asked for, 16 ms later, so the picture missed the refresh it was made for. On the
//! Intel Arc laptop (2027-01-01) mpv in full screen reached 39 to 44 frames a second out of 60.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing
)]

use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use sysdeck_compositor::output::{Output, PhysicalProperties, Subpixel};
use sysdeck_compositor::reexports::calloop::EventLoop;
use sysdeck_compositor::reexports::wayland_server::Display;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::fifo::v1::client::wp_fifo_manager_v1::WpFifoManagerV1;
use wayland_protocols::wp::fifo::v1::client::wp_fifo_v1::WpFifoV1;
use wayland_protocols::xdg::shell::client::xdg_surface::XdgSurface;
use wayland_protocols::xdg::shell::client::xdg_toplevel::XdgToplevel;
use wayland_protocols::xdg::shell::client::xdg_wm_base::XdgWmBase;

use crate::app::App;
use crate::client::ClientState;
use crate::state::State;
use crate::sync::ExplicitSync;

/// Where the program is: still starting, with its last picture held, or told to leave.
const STARTING: u8 = 0;
const HELD: u8 = 1;
const LEAVE: u8 = 2;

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
delegate_noop!(Program: ignore XdgWmBase);
delegate_noop!(Program: ignore XdgSurface);
delegate_noop!(Program: ignore XdgToplevel);
delegate_noop!(Program: ignore WpFifoManagerV1);
delegate_noop!(Program: ignore WpFifoV1);

/// A window that sets a barrier with one commit and waits for it with the next, as a program in
/// FIFO mode does with each picture.
fn program(stream: UnixStream, stage: &AtomicU8) {
    let connection = Connection::from_socket(stream).unwrap();
    let (globals, mut queue) = registry_queue_init::<Program>(&connection).unwrap();
    let handle = queue.handle();
    let compositor: WlCompositor = globals.bind(&handle, 1..=4, ()).unwrap();
    let shell: XdgWmBase = globals.bind(&handle, 1..=1, ()).unwrap();
    let fifos: WpFifoManagerV1 = globals.bind(&handle, 1..=1, ()).unwrap();
    let surface = compositor.create_surface(&handle, ());
    let xdg = shell.get_xdg_surface(&surface, &handle, ());
    let _toplevel = xdg.get_toplevel(&handle, ());
    surface.commit();
    queue.roundtrip(&mut Program).unwrap();
    let fifo = fifos.get_fifo(&surface, &handle, ());
    fifo.set_barrier();
    surface.commit();
    fifo.wait_barrier();
    surface.commit();
    queue.roundtrip(&mut Program).unwrap();
    stage.store(HELD, Ordering::SeqCst);
    while stage.load(Ordering::SeqCst) != LEAVE {
        thread::sleep(Duration::from_millis(1));
    }
}

fn an_output() -> Output {
    Output::new(
        "FIFO-1".to_owned(),
        PhysicalProperties {
            size: (600, 340).into(),
            subpixel: Subpixel::Unknown,
            make: "test".into(),
            model: "test".into(),
            serial_number: String::new(),
        },
    )
}

#[test]
fn a_draw_that_finds_nothing_new_lets_a_picture_waiting_for_its_turn_through() {
    held_then_let_go(State::nothing_new_on);
}

#[test]
fn a_refresh_lets_a_picture_waiting_for_its_turn_through() {
    held_then_let_go(State::refreshed);
}

/// A program's commit waits behind a barrier; `let_go` has to let it through.
fn held_then_let_go(let_go: fn(&mut State, &Output)) {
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
    let output = an_output();
    assert!(state.add_screen(&output));
    let (ours, theirs) = UnixStream::pair().unwrap();
    display
        .handle()
        .insert_client(ours, Arc::new(ClientState::default()))
        .unwrap();

    let stage = Arc::new(AtomicU8::new(STARTING));
    let told = stage.clone();
    let program = thread::spawn(move || program(theirs, &told));
    let dispatch = |display: &mut Display<State>, state: &mut State| {
        display.dispatch_clients(state).unwrap();
        display.flush_clients().unwrap();
    };
    let started = Instant::now();
    while stage.load(Ordering::SeqCst) != HELD {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the program did not finish"
        );
        dispatch(&mut display, &mut state);
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(state.windows.len(), 1, "the program has a window");

    // The last commit is held: nothing more happens until the barrier is let go.
    state.needs_redraw = false;
    dispatch(&mut display, &mut state);
    assert!(!state.needs_redraw, "the commit that waits is held");

    let_go(&mut state, &output);
    assert!(state.needs_redraw, "the commit that waited went through");

    stage.store(LEAVE, Ordering::SeqCst);
    program.join().unwrap();
}
