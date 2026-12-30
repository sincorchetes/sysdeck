//! What the worker does when it is told to end (`SIGTERM`, `SIGHUP`): it ends what it has in
//! hand and goes on to its own end, so that PAM is closed as it is after any session.
//!
//! Left to the signal, the worker dies where it stands: `pam_close_session` and `pam_end` are
//! not called, and what the modules opened stays open (a home that was mounted, the session
//! that logind has). It is told to end whenever the unit of the login manager is stopped, which
//! a package that is updated does.
//!
//! Nothing is closed here. The worker is only made to reach, by the way it always takes, the
//! place where it closes: before a session runs, the greeter is hung up on, so the conversation
//! ends; while one runs, its process is told to end, so the wait for it ends.

use std::{
    io,
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream},
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
use signal_hook::{
    consts::{SIGHUP, SIGTERM},
    iterator::Signals,
};

/// What ending takes of the machine, so that the order of it can be tested without one.
pub trait Machine {
    /// Ends the conversation with the greeter.
    fn hang_up(&mut self);
    /// The session has a process, which has not been waited for: what tells it apart is taken.
    fn hold(&mut self, _session: u32) {}
    /// Tells the process of the session to end.
    fn end(&mut self, session: u32);
    /// The session is over: what told it apart is let go.
    fn release(&mut self) {}
}

/// The real one: the socket of the greeter, and a signal through a pidfd of the session.
///
/// The number of the session is given back to the system once its process is waited for, and
/// may be another's at once. A signal sent by number in the moment between that wait and the end
/// of the session being said could reach another process (finding A-38 of the audit of
/// 2026-12-29), so the session is held by a pidfd from the moment it runs, while its number can
/// still be no other's, and the signal goes through it: once the process is gone, nothing has it.
pub struct System {
    greeter: UnixStream,
    session: Option<(u32, OwnedFd)>,
}

impl System {
    pub fn new(greeter: UnixStream) -> Self {
        Self {
            greeter,
            session: None,
        }
    }
}

impl Machine for System {
    fn hang_up(&mut self) {
        // A greeter that is gone already is one that was hung up on.
        let _ = self.greeter.shutdown(Shutdown::Both);
    }

    fn hold(&mut self, session: u32) {
        let held = one_process(session).and_then(|pid| pidfd_open(pid, PidfdFlags::empty()).ok());
        self.session = held.map(|pidfd| (session, pidfd));
    }

    fn end(&mut self, session: u32) {
        // Only the process that is held, never a number: a session that is gone already has
        // ended, which is what was wanted.
        if let Some((_, pidfd)) = self.session.as_ref().filter(|(held, _)| *held == session) {
            let _ = pidfd_send_signal(pidfd, Signal::TERM);
        }
    }

    fn release(&mut self) {
        self.session = None;
    }
}

/// The number of a session as one process, and only as one.
fn one_process(session: u32) -> Option<Pid> {
    let pid = i32::try_from(session).ok().filter(|pid| *pid > 0)?;
    Pid::from_raw(pid)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// No session has a process yet: the greeter is being talked to, or PAM is.
    Before,
    /// Told to end before a session had a process: the one that starts is ended at once.
    Asked,
    Running(u32),
    /// The session is over and the worker is closing: there is nothing left to end.
    Over,
}

struct State<M> {
    stage: Stage,
    machine: M,
}

/// Where the worker is, shared by the thread that hears the signals and the one that works.
pub struct Ending<M>(Arc<Mutex<State<M>>>);

impl<M> Clone for Ending<M> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<M: Machine> Ending<M> {
    pub fn new(machine: M) -> Self {
        let stage = Stage::Before;
        Self(Arc::new(Mutex::new(State { stage, machine })))
    }

    fn with<T>(&self, change: impl FnOnce(&mut State<M>) -> T) -> T {
        // A thread that panicked with the lock leaves a stage that is still true.
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut state)
    }

    /// The worker was told to end.
    pub fn asked(&self) {
        self.with(|state| match state.stage {
            Stage::Before => {
                state.stage = Stage::Asked;
                state.machine.hang_up();
            }
            Stage::Running(session) => state.machine.end(session),
            Stage::Asked | Stage::Over => {}
        });
    }
}

/// What the launcher tells of the session it runs.
pub trait Watch {
    /// The session has a process.
    fn running(&self, session: u32);
    /// The session is over: its process is gone, and its number may be another's by now.
    fn over(&self);
}

impl<M: Machine> Watch for Ending<M> {
    fn running(&self, session: u32) {
        self.with(|state| {
            let was_asked = state.stage == Stage::Asked;
            state.stage = Stage::Running(session);
            state.machine.hold(session);
            if was_asked {
                state.machine.end(session);
            }
        });
    }

    fn over(&self) {
        self.with(|state| {
            state.stage = Stage::Over;
            state.machine.release();
        });
    }
}

/// A launcher that nobody watches.
pub struct Unwatched;

impl Watch for Unwatched {
    fn running(&self, _: u32) {}
    fn over(&self) {}
}

/// From now on `SIGTERM` and `SIGHUP` do not end the worker: `ending` is told, in a thread of
/// its own. The mask of signals is not touched, so what a module of PAM starts from here still
/// ends when it is told to.
pub fn watch<M: Machine + Send + 'static>(ending: Ending<M>) -> io::Result<()> {
    let mut signals = Signals::new([SIGTERM, SIGHUP])?;
    thread::Builder::new()
        .name("ending".to_owned())
        .spawn(move || {
            for _ in signals.forever() {
                ending.asked();
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests;
