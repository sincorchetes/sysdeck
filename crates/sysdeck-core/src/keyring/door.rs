//! The door of the keyring: the socket through which its owners reach it, instead of the bus
//! (N-01; `docs/design/keyring.md`, "The door"). The service makes it in a folder of its own in
//! the runtime folder of the user (`RuntimeDirectory=` of its unit); an owner starts the service
//! through the bus, as before, and knocks there.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::Duration,
};

use sysdeck_owners::door::{self, Role};
use zbus::Connection;

use super::NAME;

/// The folder of the door in the runtime folder of the user, and the socket in it.
pub const FOLDER: &str = "sysdeck-keyring";
pub const SOCKET: &str = "door.sock";
/// How long an owner waits for the service to make its door once it was asked to start.
const START: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(50);

/// The door of the keyring under the runtime folder `runtime`.
pub fn path_in(runtime: &Path) -> PathBuf {
    runtime.join(FOLDER).join(SOCKET)
}

/// The runtime folder of this session, if it says an absolute one.
pub fn runtime() -> Option<PathBuf> {
    runtime_from(std::env::var_os("XDG_RUNTIME_DIR"))
}

fn runtime_from(said: Option<OsString>) -> Option<PathBuf> {
    let folder = PathBuf::from(said?);
    folder.is_absolute().then_some(folder)
}

/// A connection to the keyring as an owner, through its door under `runtime`: the service is
/// started through `session` if it is not running, and its door is waited for. `private` is what
/// the owner does between the two looks of the door: an owner that keeps its memory private
/// makes it so there (`door::knock`).
pub async fn connection(
    session: &Connection,
    runtime: &Path,
    private: impl FnOnce() + Send + 'static,
) -> zbus::Result<Connection> {
    start(session).await;
    reach(&path_in(runtime), START, private).await
}

/// Waits at most `wait` for the door at `path` to be there, and knocks.
async fn reach(
    path: &Path,
    wait: Duration,
    private: impl FnOnce() + Send + 'static,
) -> zbus::Result<Connection> {
    let _ = tokio::time::timeout(wait, async {
        while !path.exists() {
            tokio::time::sleep(STEP).await;
        }
    })
    .await;
    door::connection(path, Role::Owner, private).await
}

/// Asks the bus to start the service, which answers at once if it runs. A bus that cannot start
/// it leaves the door as it is: knocking says the rest.
async fn start(session: &Connection) {
    let Ok(bus) = zbus::fdo::DBusProxy::new(session).await else {
        return;
    };
    let Ok(name) = zbus::names::WellKnownName::try_from(NAME) else {
        return;
    };
    let _ = bus.start_service_by_name(name, 0).await;
}

#[cfg(test)]
mod tests;
