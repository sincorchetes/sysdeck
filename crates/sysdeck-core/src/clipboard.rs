//! The contract of the clipboard history (`sysdeck-clipboardd`, `org.sysdeck.Clipboard1`): its
//! names, its proxy and its door. **Every method is for the programs of sysdeck where the user
//! acts** (the bar, the search box, the panel), and is served only on the door, as the keyring's
//! (`docs/design/keyring.md`, "The door"): on the session bus there is the name, which starts the
//! service, and the signal `Changed`, which carries nothing. What it tells of an entry is its id
//! and its label, never its content (`docs/design/clipboard.md`).

use std::path::Path;

use sysdeck_owners::door::Place;
pub use sysdeck_owners::door::place::runtime;
use zbus::Connection;

pub const NAME: &str = "org.sysdeck.Clipboard1";
pub const PATH: &str = "/org/sysdeck/Clipboard1";
/// Where the door of the history is, in the runtime folder of the user.
pub const PLACE: Place = Place {
    folder: "sysdeck-clipboard",
};

/// A connection to the history as an owner, through its door under `runtime`: the service is
/// started through `session` if it is not running, and its door is waited for. `private` is what
/// the owner does between the two looks of the door (`sysdeck_owners::door::knock`).
pub async fn connection(
    session: &Connection,
    runtime: &Path,
    private: impl FnOnce() + Send + 'static,
) -> zbus::Result<Connection> {
    PLACE.reach(session, NAME, runtime, private).await
}

/// [`connection`] under the runtime folder of this session.
pub async fn reach(
    session: &Connection,
    private: impl FnOnce() + Send + 'static,
) -> zbus::Result<Connection> {
    let runtime = runtime().ok_or_else(|| zbus::Error::Failure("no runtime folder".into()))?;
    connection(session, &runtime, private).await
}

/// [`reach`] on the session bus.
pub async fn of_session(private: impl FnOnce() + Send + 'static) -> zbus::Result<Connection> {
    reach(&Connection::session().await?, private).await
}

/// What `List` says of an entry: id, label (`IMAGE 1920×1080` for an image) and whether it is an
/// image.
pub type Row = (u64, String, bool);

#[zbus::proxy(
    interface = "org.sysdeck.Clipboard1",
    default_service = "org.sysdeck.Clipboard1",
    default_path = "/org/sysdeck/Clipboard1"
)]
pub trait Clipboard {
    /// The newest `most` entries, newest first.
    fn list(&self, most: u32) -> zbus::Result<Vec<Row>>;
    /// Puts the entry back on the clipboard.
    fn select(&self, id: u64) -> zbus::Result<()>;
    fn delete(&self, id: u64) -> zbus::Result<()>;
    fn clear(&self) -> zbus::Result<()>;
    fn set_paused(&self, paused: bool) -> zbus::Result<()>;
    fn paused(&self) -> zbus::Result<bool>;
    /// Reads the settings again and applies them (the limits, images, pause). With the history
    /// turned off, it clears what it has and the service ends.
    fn reload(&self) -> zbus::Result<()>;

    /// The history was cleared, an entry was deleted, or it was paused or resumed. A new copy is
    /// not told: it would say what the user copies to whoever listens.
    #[zbus(signal)]
    fn changed(&self) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_the_contract() {
        assert_eq!(NAME, "org.sysdeck.Clipboard1");
        assert_eq!(PATH, "/org/sysdeck/Clipboard1");
        assert_eq!(
            PLACE.path_in(Path::new("/run/user/1000")),
            Path::new("/run/user/1000/sysdeck-clipboard/door.sock")
        );
    }
}
