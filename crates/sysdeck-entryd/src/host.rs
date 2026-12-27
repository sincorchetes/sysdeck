//! The real machine: the worker is a program beside this one, and the greeter is a unit of
//! systemd, started with `systemctl` so that this process needs no D-Bus.

use std::{
    ffi::OsString,
    io,
    os::{fd::OwnedFd, unix::net::UnixStream},
    path::PathBuf,
    process::{Command, ExitStatus, Stdio},
    thread,
    time::Duration,
};

use crate::Host;

const GREETER_UNIT: &str = "sysdeck-greeter.service";

/// `systemctl`, by its full path: it is run as root, so it is never looked for in a `PATH`.
/// Where it is not in `/usr/bin` (NixOS), the build says where, as it does for the worker.
pub const SYSTEMCTL: &str = match option_env!("SYSDECK_SYSTEMCTL") {
    Some(path) => path,
    None => "/usr/bin/systemctl",
};

pub struct SystemHost {
    pub worker: PathBuf,
    pub systemctl: PathBuf,
    pub seat: String,
    pub vt: u32,
    /// The language of the machine, for the names of the sessions.
    pub lang: OsString,
    /// `XDG_DATA_DIRS` of the unit, where NixOS keeps the sessions. Root sets it, and the
    /// files found are still checked for who owns them.
    pub data_dirs: Option<OsString>,
    /// The file the worker holds locked while it lives (see `sysdeck-entry-worker`).
    pub lock: PathBuf,
}

impl SystemHost {
    /// `systemctl`, by the path it was given and with nothing of the environment of this
    /// process: it is run as root.
    fn systemctl(&self) -> Command {
        let mut systemctl = Command::new(&self.systemctl);
        systemctl.env_clear();
        systemctl
    }

    /// Asks systemd for a start without waiting for it to be up: the greeter connects here, so
    /// waiting would be waiting for ourselves.
    fn start(&self, unit: &str) -> io::Result<()> {
        let status = self
            .systemctl()
            .args(["--no-block", "start", unit])
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("systemctl ended with {status}")))
        }
    }
}

impl Host for SystemHost {
    fn start_greeter(&mut self) -> io::Result<()> {
        self.start(GREETER_UNIT)
    }

    fn greeter_running(&mut self) -> bool {
        // A `systemctl` that cannot be run says nothing: taken as running, so that a broken
        // machine is not given a console over a greeter that works.
        self.systemctl()
            .args(["--quiet", "is-active", GREETER_UNIT])
            .status()
            .map_or(true, |status| status.success())
    }

    fn console(&mut self) -> io::Result<()> {
        self.start(&format!("getty@tty{}.service", self.vt))
    }

    fn serve(&mut self, connection: UnixStream) -> io::Result<ExitStatus> {
        // A clean environment: nothing of the supervisor's reaches a root process that reads
        // passwords but what is named here.
        let mut worker = Command::new(&self.worker);
        worker.env_clear();
        if let Some(dirs) = &self.data_dirs {
            worker.env("XDG_DATA_DIRS", dirs);
        }
        worker
            .args([&self.seat, &self.vt.to_string()])
            .env("LANG", &self.lang)
            .env("SYSDECK_SEAT_LOCK", &self.lock)
            .stdin(Stdio::from(OwnedFd::from(connection)))
            .stdout(Stdio::null())
            .status()
    }

    fn pause(&mut self, wait: Duration) {
        thread::sleep(wait);
    }
}

#[cfg(test)]
mod tests;
