//! X11 programs (games, Steam) through `xwayland-satellite`: a program of its own that is an
//! ordinary client of ours and the window manager of its X server, so a bug in either stays out
//! of the compositor.
//!
//! The compositor holds the sockets of the X display and starts the satellite, giving it
//! those sockets, when the first X program connects; so while there is none, neither the
//! satellite nor the X server runs. If it stops, the compositor listens again and starts it
//! at the next connection.

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::os::unix::net::UnixListener;
use std::process::Child;
use std::thread;
use std::time::{Duration, Instant};

use smithay::reexports::calloop::channel::{self, Event, Sender};
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{Interest, LoopHandle, Mode, PostAction, RegistrationToken};

use crate::app::App;
use crate::state::State;
use crate::xsockets::{XSockets, is_free};

const PROGRAM: &str = "xwayland-satellite";
/// Displays looked at before giving up.
const DISPLAYS: u32 = 32;
/// Time before listening again; each quick stop in a row doubles it.
const FIRST_DELAY: Duration = Duration::from_secs(1);
/// What a program that ran this long did well: the stops before it are forgotten.
const HEALTHY: Duration = Duration::from_secs(60);
/// Quick stops in a row after which X is given up, so a broken program does not loop.
const GIVE_UP_AFTER: u32 = 5;

/// The X display of the session while it is on offer.
pub struct XServer {
    program: OsString,
    display: String,
    sockets: XSockets,
    /// What watches each socket for a first connection.
    watchers: Vec<RegistrationToken>,
    events: LoopHandle<'static, App>,
    /// Told how long the satellite ran when it stops.
    stopped: Sender<Duration>,
    quick_stops: u32,
}

impl State {
    /// Offers an X display, or what `SYSDECK_WM_XWAYLAND` names to run; an empty name is no X.
    /// Programs started afterwards are told its display.
    pub fn start_xwayland(&mut self, events: &LoopHandle<'static, App>) {
        let program = env::var_os("SYSDECK_WM_XWAYLAND").unwrap_or_else(|| PROGRAM.into());
        if program.is_empty() {
            return;
        }
        let Some(number) = free_display(is_free) else {
            eprintln!("sysdeck-wm: no free X display");
            return;
        };
        match offer(events, program, number) {
            Ok(server) => {
                self.x_display = Some(OsString::from(&server.display));
                self.x_server = Some(server);
            }
            Err(error) => eprintln!("sysdeck-wm: X programs will not run: {error}"),
        }
    }

    /// An X program connected to socket number `index`: the satellite is started with them.
    pub fn satellite_wanted(&mut self, index: usize) {
        let Some(server) = &self.x_server else {
            return;
        };
        // The other socket is not watched while the satellite runs; this one's watcher is
        // taken away by the answer it gives.
        for (other, watcher) in server.watchers.iter().enumerate() {
            if other != index {
                let _ = server.events.disable(watcher);
            }
        }
        let mut command = self.command(&server.program);
        command.arg(&server.display);
        let started = server.sockets.lent(|descriptors| {
            for descriptor in descriptors {
                command.args(["-listenfd", &descriptor.to_string()]);
            }
            command.spawn()
        });
        let stopped = server.stopped.clone();
        match started.and_then(|spawned| spawned) {
            Ok(child) => {
                thread::spawn(move || wait_for(child, &stopped));
            }
            Err(error) => {
                eprintln!("sysdeck-wm: the satellite did not start: {error}");
                self.satellite_stopped(Duration::ZERO);
            }
        }
    }

    /// The satellite stopped after running for `ran`: it is waited a while, longer if it keeps
    /// stopping at once, and X programs may start it again; after too many stops X is given up
    /// and the programs that connect are refused.
    fn satellite_stopped(&mut self, ran: Duration) {
        let Some(server) = &mut self.x_server else {
            return;
        };
        eprintln!("sysdeck-wm: X programs stopped after {ran:?}");
        let Some((delay, quick)) = after_stopping(ran, server.quick_stops) else {
            eprintln!("sysdeck-wm: X programs are given up: they stopped {GIVE_UP_AFTER} times");
            self.x_server = None;
            return;
        };
        server.quick_stops = quick;
        let timer = Timer::from_duration(delay);
        let inserted = server.events.insert_source(timer, |_, _, app| {
            app.state.listen_again();
            TimeoutAction::Drop
        });
        if inserted.is_err() {
            eprintln!("sysdeck-wm: X programs cannot be offered again");
            self.x_server = None;
        }
    }

    fn listen_again(&mut self) {
        let Some(server) = &self.x_server else {
            return;
        };
        for watcher in &server.watchers {
            if let Err(error) = server.events.enable(watcher) {
                eprintln!("sysdeck-wm: X programs cannot be offered again: {error}");
            }
        }
    }
}

/// Makes the display and watches its sockets for the first program that connects.
fn offer(
    events: &LoopHandle<'static, App>,
    program: OsString,
    number: u32,
) -> Result<XServer, Box<dyn Error>> {
    let sockets = XSockets::bind(number)?;
    let (stopped, receiver) = channel::channel::<Duration>();
    let mut watchers = Vec::new();
    for (index, listener) in sockets.listeners().iter().enumerate() {
        match watch(events, listener, index) {
            Ok(watcher) => watchers.push(watcher),
            Err(error) => {
                watchers
                    .into_iter()
                    .for_each(|watcher| events.remove(watcher));
                return Err(error);
            }
        }
    }
    events
        .insert_source(receiver, |event, (), app| {
            if let Event::Msg(ran) = event {
                app.state.satellite_stopped(ran);
            }
        })
        .map_err(|error| Box::<dyn Error>::from(error.error))?;
    Ok(XServer {
        program,
        display: format!(":{number}"),
        sockets,
        watchers,
        events: events.clone(),
        stopped,
        quick_stops: 0,
    })
}

fn watch(
    events: &LoopHandle<'static, App>,
    listener: &UnixListener,
    index: usize,
) -> Result<RegistrationToken, Box<dyn Error>> {
    // A copy is watched, so the socket stays ours to lend.
    let source = Generic::new(listener.try_clone()?, Interest::READ, Mode::Level);
    events
        .insert_source(source, move |_, _, app| {
            app.state.satellite_wanted(index);
            Ok(PostAction::Disable)
        })
        .map_err(|error| Box::<dyn Error>::from(error.error))
}

/// Waits for the satellite and says how long it ran.
fn wait_for(mut child: Child, stopped: &Sender<Duration>) {
    let started = Instant::now();
    let _ = child.wait();
    // The compositor may be gone: then nobody is to be told.
    let _ = stopped.send(started.elapsed());
}

/// How long to wait before offering X again and how many quick stops there are now, or
/// nothing once there are too many. `stops` are those before this one.
fn after_stopping(ran: Duration, stops: u32) -> Option<(Duration, u32)> {
    let quick = if ran >= HEALTHY {
        0
    } else {
        stops.saturating_add(1)
    };
    if quick >= GIVE_UP_AFTER {
        return None;
    }
    let doubled = 1_u32
        .checked_shl(quick.saturating_sub(1))
        .unwrap_or(u32::MAX);
    Some((FIRST_DELAY.saturating_mul(doubled), quick))
}

fn free_display(free: impl Fn(u32) -> bool) -> Option<u32> {
    (0..=DISPLAYS).find(|number| free(*number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_display_nobody_has_is_taken() {
        assert_eq!(free_display(|_| true), Some(0));
        assert_eq!(free_display(|n| n >= 2), Some(2));
        assert_eq!(free_display(|n| n == DISPLAYS), Some(DISPLAYS));
        assert_eq!(free_display(|_| false), None);
    }

    #[test]
    fn each_quick_stop_waits_twice_as_long_until_it_is_given_up() {
        let quick = Duration::from_secs(2);
        assert_eq!(after_stopping(quick, 0), Some((Duration::from_secs(1), 1)));
        assert_eq!(after_stopping(quick, 1), Some((Duration::from_secs(2), 2)));
        assert_eq!(after_stopping(quick, 2), Some((Duration::from_secs(4), 3)));
        assert_eq!(after_stopping(quick, 3), Some((Duration::from_secs(8), 4)));
        assert_eq!(after_stopping(quick, 4), None);
    }

    #[test]
    fn a_program_that_ran_well_is_offered_again_with_the_stops_forgotten() {
        assert_eq!(
            after_stopping(HEALTHY, 4),
            Some((Duration::from_secs(1), 0))
        );
        assert_eq!(after_stopping(HEALTHY - Duration::from_millis(1), 4), None);
    }
}
