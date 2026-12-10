//! The event loop: the clients of the socket, the window of the host and what to redraw.

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::time::Duration;

use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{EventLoop, Interest, Mode, PostAction};
use smithay::reexports::wayland_server::Display;
use smithay::wayland::socket::ListeningSocketSource;

use crate::screen::Screen;
use crate::state::{ClientState, State};
use crate::sync::ExplicitSync;

/// What the sources of the event loop work on.
pub struct App {
    pub display: Display<State>,
    pub state: State,
    pub screen: Screen,
}

pub fn run(program: &[OsString]) -> Result<(), Box<dyn Error>> {
    let mut event_loop: EventLoop<'static, App> = EventLoop::try_new()?;
    let display: Display<State> = Display::new()?;
    let socket = ListeningSocketSource::new_auto()?;
    let name = socket.socket_name().to_os_string();

    let sync = ExplicitSync::new(event_loop.handle());
    let mut state = State::new(
        &display.handle(),
        event_loop.get_signal(),
        name.clone(),
        sync,
    )?;
    let screen = Screen::open(&event_loop.handle(), &mut state)?;

    event_loop
        .handle()
        .insert_source(socket, |stream, _, app| {
            let client = Arc::new(ClientState::default());
            if let Err(error) = app.display.handle().insert_client(stream, client) {
                eprintln!("sysdeck-wm: a client could not connect: {error}");
            }
        })?;
    // A copy of the descriptor is watched, so the display stays ours to dispatch.
    let requests = display.as_fd().try_clone_to_owned()?;
    event_loop.handle().insert_source(
        Generic::new(requests, Interest::READ, Mode::Level),
        |_, _, app| {
            app.display.dispatch_clients(&mut app.state)?;
            Ok(PostAction::Continue)
        },
    )?;

    eprintln!(
        "sysdeck-wm: listening on WAYLAND_DISPLAY={}",
        name.to_string_lossy()
    );
    if let Some((first, arguments)) = program.split_first() {
        state.start(first, arguments);
    }

    let mut app = App {
        display,
        state,
        screen,
    };
    // For measuring: it can be told to leave after a while, and to say what its frames took.
    let limit = env::var("SYSDECK_WM_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .map(Duration::from_secs);
    if let Some(limit) = limit {
        event_loop
            .handle()
            .insert_source(Timer::from_duration(limit), |_, _, app| {
                app.state.stop.stop();
                TimeoutAction::Drop
            })?;
    }
    event_loop.run(None, &mut app, |app| {
        app.state.sync.forget_the_gone();
        app.screen.take_buffers(&mut app.state);
        app.screen.redraw_if_needed(&mut app.state);
        if let Err(error) = app.display.flush_clients() {
            eprintln!("sysdeck-wm: could not answer the clients: {error}");
        }
    })?;
    if env::var_os("SYSDECK_WM_TIMINGS").is_some() {
        eprintln!("sysdeck-wm: {}", app.screen.timings.summary());
    }
    Ok(())
}
