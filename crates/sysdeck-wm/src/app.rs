//! The event loop: the clients of the socket, the window of the host and what to redraw.

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::time::Duration;

use sysdeck_compositor::reexports::calloop::generic::Generic;
use sysdeck_compositor::reexports::calloop::timer::{TimeoutAction, Timer};
use sysdeck_compositor::reexports::calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction};
use sysdeck_compositor::reexports::wayland_server::Display;
use sysdeck_compositor::wayland::socket::ListeningSocketSource;
use sysdeck_look::Watch;

use crate::client::ClientState;
use crate::logind;
use crate::screen::Screen;
use crate::state::State;
use crate::sync::ExplicitSync;
use crate::watchdog::{self, BEAT_EVERY, Heartbeat};

/// What the sources of the event loop work on.
pub struct App {
    pub events: LoopHandle<'static, App>,
    pub display: Display<State>,
    pub state: State,
    pub screen: Screen,
}

/// Does something once, the seconds that an environment variable says from now.
fn after(
    events: &EventLoop<'static, App>,
    variable: &str,
    action: fn(&mut State),
) -> Result<(), Box<dyn Error>> {
    let seconds = env::var(variable)
        .ok()
        .and_then(|seconds| seconds.parse().ok());
    if let Some(seconds) = seconds {
        let timer = Timer::from_duration(Duration::from_secs(seconds));
        events.handle().insert_source(timer, move |_, _, app| {
            action(&mut app.state);
            TimeoutAction::Drop
        })?;
    }
    Ok(())
}

/// Wakes the loop every few seconds, so that a compositor with nothing to do is not taken for
/// one that hangs: the loop beats at each turn, and this makes it turn.
fn keep_beating(
    events: &LoopHandle<'static, App>,
    heartbeat: &Heartbeat,
) -> Result<(), Box<dyn Error>> {
    let heartbeat = heartbeat.clone();
    let timer = Timer::from_duration(BEAT_EVERY);
    events.insert_source(timer, move |_, _, _| {
        heartbeat.beat();
        TimeoutAction::ToDuration(BEAT_EVERY)
    })?;
    Ok(())
}

/// Redraws when the user chooses other colors.
fn follow_colors(events: &LoopHandle<'static, App>) {
    let watch = match Watch::of_user() {
        Ok(watch) => watch,
        Err(error) => {
            return eprintln!("sysdeck-wm: the colors will not follow a change: {error}");
        }
    };
    let source = Generic::new(watch, Interest::READ, Mode::Level);
    let inserted = events.insert_source(source, |_, watch, app| {
        if let Some(colors) = watch.changed() {
            app.state.colors = colors;
            app.state.needs_redraw = true;
        }
        Ok(PostAction::Continue)
    });
    if let Err(error) = inserted {
        eprintln!("sysdeck-wm: the colors will not follow a change: {error}");
    }
}

pub fn run(program: &[OsString]) -> Result<(), Box<dyn Error>> {
    crate::limits::raise_open_files();
    crate::policy::install();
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
        event_loop.handle(),
    )?;
    let screen = Screen::open(&event_loop.handle(), &mut state)?;
    state.reload_wmconf();
    state.run_autostart();
    if state.bare {
        state.lock.hint = logind::follow(&event_loop.handle());
    }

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
            app.state.compat.color.flush_information();
            Ok(PostAction::Continue)
        },
    )?;

    eprintln!(
        "sysdeck-wm: listening on WAYLAND_DISPLAY={}",
        name.to_string_lossy()
    );
    follow_colors(&event_loop.handle());
    state.start_xwayland(&event_loop.handle());
    state.start_bar();
    state.start_notifier();
    state.start_agent();
    state.start_portal();
    state.start_input_method();
    if let Some((first, arguments)) = program.split_first() {
        state.start(first, arguments);
    }

    let mut app = App {
        events: event_loop.handle(),
        display,
        state,
        screen,
    };
    // For measuring and trying: leave after a while, or lock where no key can be pressed.
    after(&event_loop, "SYSDECK_WM_SECONDS", |state| state.stop.stop())?;
    after(&event_loop, "SYSDECK_WM_LOCK_AFTER", State::lock_screen)?;
    let heartbeat = watchdog::start();
    keep_beating(&event_loop.handle(), &heartbeat)?;
    event_loop.run(None, &mut app, |app| {
        heartbeat.beat();
        app.state.sync.forget_the_gone();
        if app.state.lock.lost_surface() {
            app.state.needs_redraw = true;
        }
        app.state.look_for_inhibitors();
        app.state.tell_workspaces();
        app.state.tell_capture();
        app.screen.take_buffers(&mut app.state);
        app.screen.redraw_if_needed(&mut app.state);
        if let Err(error) = app.display.flush_clients() {
            eprintln!("sysdeck-wm: could not answer the clients: {error}");
        }
    })?;
    app.state.forget_session_files();
    if env::var_os("SYSDECK_WM_TIMINGS").is_some() {
        let timings = app.screen.timings();
        eprintln!("sysdeck-wm: {} {}", timings.summary(), timings.planes());
        eprintln!("sysdeck-wm: {}", app.state.buffers.summary());
        eprintln!("sysdeck-wm: {}", timings.handed_summary());
        eprintln!("sysdeck-wm: {}", timings.gpu_summary());
        eprintln!("sysdeck-wm: {}", app.state.latency.summary());
        let focused = app.state.buffers.focused_summary(timings.running_ms());
        eprintln!("sysdeck-wm: {focused}");
        eprintln!("sysdeck-wm: {}", app.state.pace.summary());
    }
    Ok(())
}
