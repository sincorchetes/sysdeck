//! Where the door of a service is, on both sides: the service makes the socket in a folder of its
//! own in the runtime folder of the user (`RuntimeDirectory=` of its unit, mode 0700), and an
//! owner starts the service through the bus, waits for the socket and knocks.

use std::{
    ffi::OsString,
    fs::{self, DirBuilder},
    io,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt},
        net::UnixListener,
    },
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use zbus::Connection;

use super::{Role, knock, on_a_thread, speak};

/// The socket of a door, in its folder.
pub const SOCKET: &str = "door.sock";
/// How long an owner waits for a service to make its door once it was asked to start.
pub const START: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(50);

/// The door of one service: the folder it is in, under the runtime folder of the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub folder: &'static str,
}

impl Place {
    /// The socket of this door under the runtime folder `runtime`.
    pub fn path_in(self, runtime: &Path) -> PathBuf {
        runtime.join(self.folder).join(SOCKET)
    }

    /// The service's side: the socket, made now, where its environment says.
    pub fn open(self) -> io::Result<UnixListener> {
        let folder = self
            .folder_of(std::env::var_os("RUNTIME_DIRECTORY"), runtime())
            .ok_or_else(|| io::Error::other("no runtime folder"))?;
        open_in(&folder)
    }

    /// The folder of the door: the first of those systemd made for the service (`made`, as
    /// `RUNTIME_DIRECTORY` says them), or this one under the runtime folder.
    pub(crate) fn folder_of(
        self,
        made: Option<OsString>,
        runtime: Option<PathBuf>,
    ) -> Option<PathBuf> {
        let made = made
            .and_then(|folders| std::env::split_paths(&folders).next())
            .filter(|folder| folder.is_absolute());
        made.or_else(|| runtime.map(|runtime| runtime.join(self.folder)))
    }

    /// An owner's side: a connection to the service `name` at this door under `runtime`. The
    /// service is started through `session` if it is not running, and its door is waited for.
    /// `private` is what the owner does between the two looks (`knock`).
    pub async fn reach(
        self,
        session: &Connection,
        name: &str,
        runtime: &Path,
        private: impl FnOnce() + Send + 'static,
    ) -> zbus::Result<Connection> {
        start(session, name).await;
        reach_within(&self.path_in(runtime), START, private).await
    }
}

/// The runtime folder of this session, if it says an absolute one.
pub fn runtime() -> Option<PathBuf> {
    runtime_from(std::env::var_os("XDG_RUNTIME_DIR"))
}

pub(crate) fn runtime_from(said: Option<OsString>) -> Option<PathBuf> {
    let folder = PathBuf::from(said?);
    folder.is_absolute().then_some(folder)
}

/// The socket of a door in `folder`. A folder that is not this user's alone is not one to listen
/// in: anybody who could write there could put another socket in its place.
pub fn open_in(folder: &Path) -> io::Result<UnixListener> {
    DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(folder)?;
    let meta = fs::metadata(folder)?;
    if meta.uid() != rustix::process::getuid().as_raw() || meta.mode() & 0o077 != 0 {
        return Err(io::Error::other(format!(
            "{} is not this user's alone",
            folder.display()
        )));
    }
    let socket = folder.join(SOCKET);
    // One that a service that is gone left behind.
    if fs::symlink_metadata(&socket).is_ok() {
        fs::remove_file(&socket)?;
    }
    UnixListener::bind(&socket)
}

/// Where a door is, for the journal.
pub fn path_of(listener: &UnixListener) -> Option<PathBuf> {
    listener
        .local_addr()
        .ok()?
        .as_pathname()
        .map(Path::to_owned)
}

/// Waits at most `wait` for the door at `path` to be there, and knocks as an owner.
pub(crate) async fn reach_within(
    path: &Path,
    wait: Duration,
    private: impl FnOnce() + Send + 'static,
) -> zbus::Result<Connection> {
    let path = path.to_owned();
    let stream = on_a_thread(move || {
        let since = Instant::now();
        while !path.exists() && since.elapsed() < wait {
            thread::sleep(STEP);
        }
        knock(&path, Role::Owner, private)
    })
    .await?;
    speak(stream).await
}

/// Asks the bus to start the service `name`, which answers at once if it runs. A bus that cannot
/// start it leaves the door as it is: knocking says the rest.
pub(crate) async fn start(session: &Connection, name: &str) {
    let Ok(bus) = zbus::fdo::DBusProxy::new(session).await else {
        return;
    };
    let Ok(name) = zbus::names::WellKnownName::try_from(name) else {
        return;
    };
    let _ = bus.start_service_by_name(name, 0).await;
}

#[cfg(test)]
mod tests;
