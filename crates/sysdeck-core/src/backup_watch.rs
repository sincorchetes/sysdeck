//! The contract of the service of the session that follows the system backups for the programs of
//! the user (`sysdeck-backup-watch`, `org.sysdeck.BackupWatch1`): its names, its door and what it
//! says, which is the summary of `org.sysdeck.Backups1` and nothing more, so **no name, no path and
//! no text** (`backups::summary`). Every method is for the programs of sysdeck (told by
//! `sysdeck-owners`), and is served only on the door, as the keyring's (`docs/design/keyring.md`,
//! "The door"): on the session bus there is the name, which starts the service, and the signal
//! `Changed`, which carries nothing. See `docs/design/backups.md`, "State and alarms".

use std::path::Path;

use sysdeck_owners::door::Place;
pub use sysdeck_owners::door::place::runtime;
use zbus::Connection;

pub const NAME: &str = "org.sysdeck.BackupWatch1";
pub const PATH: &str = "/org/sysdeck/BackupWatch1";
/// Where the door of the service is, in the runtime folder of the user.
pub const PLACE: Place = Place {
    folder: "sysdeck-backup-watch",
};

/// A connection to the service as an owner, through its door under `runtime`: the service is
/// started through `session` if it is not running, and its door is waited for. `private` is what
/// the owner does between the two looks of the door (`sysdeck_owners::door::knock`).
pub async fn connection(
    session: &Connection,
    runtime: &Path,
    private: impl FnOnce() + Send + 'static,
) -> zbus::Result<Connection> {
    PLACE.reach(session, NAME, runtime, private).await
}

/// What `Status` says: whether the service of the system answered the last time it was asked (when it
/// did not, the summary is the last one it did answer, and a program shows it as not known), and the
/// summary.
pub type Status = (bool, crate::backups::summary::Wire);

/// The service of the session, as the bar and the panel ask it.
#[zbus::proxy(
    interface = "org.sysdeck.BackupWatch1",
    default_service = "org.sysdeck.BackupWatch1",
    default_path = "/org/sysdeck/BackupWatch1"
)]
pub trait BackupWatch {
    /// Whether the service of the system answered the last time, and the summary.
    fn status(&self) -> zbus::Result<Status>;

    /// The summary changed, or the service of the system came or went. It carries nothing.
    #[zbus(signal)]
    fn changed(&self) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_the_contract() {
        assert_eq!(NAME, "org.sysdeck.BackupWatch1");
        assert_eq!(PATH, "/org/sysdeck/BackupWatch1");
        assert_eq!(
            PLACE.path_in(Path::new("/run/user/1000")),
            Path::new("/run/user/1000/sysdeck-backup-watch/door.sock")
        );
    }
}
