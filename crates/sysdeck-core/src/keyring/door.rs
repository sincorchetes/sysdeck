//! The door of the keyring: the socket through which its owners reach it, instead of the bus
//! (N-01; `docs/design/keyring.md`, "The door"). The service makes it in a folder of its own in
//! the runtime folder of the user (`RuntimeDirectory=` of its unit); an owner starts the service
//! through the bus, as before, and knocks there (`sysdeck_owners::door::place`).

use std::path::{Path, PathBuf};

use sysdeck_owners::door::Place;
pub use sysdeck_owners::door::place::runtime;
use zbus::Connection;

use super::NAME;

/// The folder of the door in the runtime folder of the user.
pub const FOLDER: &str = "sysdeck-keyring";
/// Where the door of the keyring is.
pub const PLACE: Place = Place { folder: FOLDER };

/// The door of the keyring under the runtime folder `runtime`.
pub fn path_in(runtime: &Path) -> PathBuf {
    PLACE.path_in(runtime)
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
    PLACE.reach(session, NAME, runtime, private).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_door_is_in_a_folder_of_its_own_in_the_runtime_folder() {
        assert_eq!(
            path_in(Path::new("/run/user/1000")),
            PathBuf::from("/run/user/1000/sysdeck-keyring/door.sock")
        );
    }
}
