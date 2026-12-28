//! Starting the session as the user, through `sysdeck-session-exec` (decision D1), and waiting
//! for it to end. The worker stays as root to close the PAM session afterwards.

use std::{
    io::{self, Write},
    path::PathBuf,
    process::{Command, ExitStatus, Stdio},
};

use sysdeck_pam::UserName;

use crate::{
    Environment,
    ending::{Unwatched, Watch},
};

pub trait Launcher {
    /// Runs the session and returns when it ends.
    fn run(
        &mut self,
        user: &UserName,
        command: &[String],
        environment: &Environment,
    ) -> io::Result<ExitStatus>;
}

pub struct HelperLauncher {
    helper: PathBuf,
    watch: Box<dyn Watch>,
}

impl HelperLauncher {
    /// `helper` is the full path of `sysdeck-session-exec`: it is run as root, so it is never
    /// looked for in a `PATH`.
    pub fn new(helper: impl Into<PathBuf>) -> Self {
        Self {
            helper: helper.into(),
            watch: Box::new(Unwatched),
        }
    }

    /// Tells `watch` which process the session is while it runs, so that a worker that is told
    /// to end can end it and close PAM afterwards.
    #[must_use]
    pub fn telling(mut self, watch: impl Watch + 'static) -> Self {
        self.watch = Box::new(watch);
        self
    }
}

impl Launcher for HelperLauncher {
    fn run(
        &mut self,
        user: &UserName,
        command: &[String],
        environment: &Environment,
    ) -> io::Result<ExitStatus> {
        // The helper starts as root: nothing in its environment, so that no variable reaches the
        // loader. The environment of the session goes on its input.
        let mut child = Command::new(&self.helper)
            .arg(user.as_str())
            .args(command)
            .env_clear()
            .stdin(Stdio::piped())
            .spawn()?;
        self.watch.running(child.id());
        // It was asked to be a pipe. The input is closed as soon as it is written, or not at all.
        let written = match child.stdin.take() {
            Some(mut input) => input.write_all(&environment.input()),
            None => Err(io::Error::other("the helper has no input")),
        };
        // Waited for whatever happened to the write, so that no process is left behind.
        let status = child.wait();
        // Its process is gone, whatever the wait said: nothing is told to end from here on.
        self.watch.over();
        let status = status?;
        written?;
        Ok(status)
    }
}

const GREETER_UNIT: &str = "sysdeck-greeter.service";

/// Runs a session only once the greeter's unit has stopped. The greeter hanging up is not
/// enough: its compositor is still there for a moment, holding the screen.
pub struct AfterGreeter<L> {
    session: L,
    systemctl: PathBuf,
}

impl<L> AfterGreeter<L> {
    pub fn new(session: L, systemctl: impl Into<PathBuf>) -> Self {
        Self {
            session,
            systemctl: systemctl.into(),
        }
    }

    /// Returns when the unit is stopped.
    fn stop_greeter(&self) -> io::Result<()> {
        let status = Command::new(&self.systemctl)
            .args(["stop", GREETER_UNIT])
            .env_clear()
            .stdin(Stdio::null())
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("systemctl ended with {status}")))
        }
    }
}

impl<L: Launcher> Launcher for AfterGreeter<L> {
    fn run(
        &mut self,
        user: &UserName,
        command: &[String],
        environment: &Environment,
    ) -> io::Result<ExitStatus> {
        // The user is in and the greeter has left: not stopping its unit is not a reason to
        // keep them out.
        if let Err(error) = self.stop_greeter() {
            crate::note(
                &mut io::stderr(),
                &format!("the greeter's unit was not stopped: {error}"),
            );
        }
        self.session.run(user, command, environment)
    }
}

#[cfg(test)]
mod tests;
