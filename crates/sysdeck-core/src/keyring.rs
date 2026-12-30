//! The contract of the keyring service (`sysdeck-keyringd`, `org.sysdeck.Keyring1` on the
//! session bus): its names, its proxy, and the pipes in which secrets travel. A secret is never
//! an argument of a message: the bus daemon would hold a copy that nobody wipes.

use std::collections::HashMap;

pub mod batch;
pub mod door;
pub mod location;
pub mod pipe;
pub mod prompt;

pub const NAME: &str = "org.sysdeck.Keyring1";
pub const PATH: &str = "/org/sysdeck/Keyring1";

/// What `List` says of an entry: id, kind, name and attributes. Never a secret.
pub use location::vault_folder;

pub type Row = (String, String, String, HashMap<String, String>);

/// The kinds of entry, as the service says them.
pub const KINDS: [&str; 4] = ["password", "secret", "totp", "network"];

#[zbus::proxy(
    interface = "org.sysdeck.Keyring1",
    default_service = "org.sysdeck.Keyring1",
    default_path = "/org/sysdeck/Keyring1"
)]
pub trait Keyring {
    /// Whether the vault is there, and whether it is unlocked.
    fn status(&self) -> zbus::Result<(bool, bool)>;
    fn create(&self, password: zbus::OwnedFd) -> zbus::Result<()>;
    /// Makes the vault with a first way in of this kind (`own`, `login` or `recovery`).
    fn create_with_slot(&self, slot: &str, password: zbus::OwnedFd) -> zbus::Result<()>;
    /// Opens the vault with the password of the login, for the helper that the login manager
    /// starts: a wrong one is remembered if the vault has a `login` slot.
    fn unlock_with_login(&self, password: zbus::OwnedFd) -> zbus::Result<()>;
    /// The vault now also opens with this password, as the password of the login.
    fn set_login_slot(&self, password: zbus::OwnedFd) -> zbus::Result<()>;
    fn remove_login_slot(&self) -> zbus::Result<()>;
    /// The ways in the vault has: `own`, `login`, `recovery`.
    fn slots(&self) -> zbus::Result<Vec<String>>;
    fn unlock(&self, password: zbus::OwnedFd) -> zbus::Result<()>;
    fn set_password(&self, password: zbus::OwnedFd) -> zbus::Result<()>;
    fn lock(&self) -> zbus::Result<()>;
    /// Asks the user for the password in a window of the session, or for a new one if there is
    /// no vault yet, and returns when it is open. May take as long as the user does.
    fn unlock_with_prompt(&self) -> zbus::Result<()>;
    /// Someone is using it: the wait for the idle time starts again. Listing does not.
    fn touch(&self) -> zbus::Result<()>;
    fn list(&self) -> zbus::Result<Vec<Row>>;
    fn add(
        &self,
        kind: &str,
        name: &str,
        attributes: HashMap<String, String>,
        secret: zbus::OwnedFd,
        notes: zbus::OwnedFd,
    ) -> zbus::Result<String>;
    fn change(
        &self,
        id: &str,
        name: &str,
        attributes: HashMap<String, String>,
        secret: zbus::OwnedFd,
        notes: zbus::OwnedFd,
    ) -> zbus::Result<()>;
    /// Adds and replaces many entries at once, all or none, in one write: the pipe holds a
    /// batch (`batch::encode`). Gives how many were added and how many replaced.
    fn add_many(&self, batch: zbus::OwnedFd) -> zbus::Result<(u32, u32)>;
    fn delete(&self, id: &str) -> zbus::Result<()>;
    fn get_secret(&self, id: &str) -> zbus::Result<zbus::OwnedFd>;
    fn get_notes(&self, id: &str) -> zbus::Result<zbus::OwnedFd>;
    /// The code of a one-time entry now, and the seconds it lasts.
    fn code(&self, id: &str) -> zbus::Result<(String, u32)>;

    #[zbus(signal)]
    fn locked(&self) -> zbus::Result<()>;
    #[zbus(signal)]
    fn unlocked(&self) -> zbus::Result<()>;
}

/// What the user tried to save after another program wrote the vault file: it was refused, and
/// it is kept apart in memory of the service so that it is not lost. Only the export of the
/// panel reads it. Nothing else of the service gives it: not `List`, not Secret Service.
#[zbus::proxy(
    interface = "org.sysdeck.Keyring1.Unsaved",
    default_service = "org.sysdeck.Keyring1",
    default_path = "/org/sysdeck/Keyring1"
)]
pub trait Unsaved {
    /// Whether a save was refused and its entries are kept apart.
    fn pending(&self) -> zbus::Result<bool>;
    /// Id, kind, name and attributes of each entry of what was refused.
    fn list(&self) -> zbus::Result<Vec<Row>>;
    fn get_secret(&self, id: &str) -> zbus::Result<zbus::OwnedFd>;
    fn get_notes(&self, id: &str) -> zbus::Result<zbus::OwnedFd>;
}

/// Where the window that asks for the password of the keyring says that it is there, before it
/// makes its memory private: the keyring reads which program it is then, and believes its
/// answers afterwards. It never starts the keyring: with none running there is nobody to tell.
#[zbus::proxy(
    interface = "org.sysdeck.Keyring1.Prompter",
    default_service = "org.sysdeck.Keyring1",
    default_path = "/org/sysdeck/Keyring1"
)]
pub trait PrompterDesk {
    #[zbus(no_autostart)]
    fn here(&self) -> zbus::Result<()>;
}

/// Whether the keyring is there and open, asked **without starting it**: a program that only
/// wants to know must not make the service start (and make a folder) for a user who never
/// made a keyring.
pub async fn is_open(session: &zbus::Connection) -> bool {
    let Ok(bus) = zbus::fdo::DBusProxy::new(session).await else {
        return false;
    };
    let Ok(name) = zbus::names::BusName::try_from(NAME) else {
        return false;
    };
    if !bus.name_has_owner(name).await.unwrap_or(false) {
        return false;
    }
    let Ok(keyring) = KeyringProxy::new(session).await else {
        return false;
    };
    keyring
        .status()
        .await
        .is_ok_and(|(exists, unlocked)| exists && unlocked)
}

#[cfg(test)]
mod tests;
