//! Who may talk to `org.sysdeck.Keyring1`: the programs of sysdeck that are installed (the rule
//! is `sysdeck-owners`'s) and, of them, these.

use zbus::Connection;

pub use sysdeck_owners::{Denied, Everyone, Owners, reason};

/// The names of the executables that may ask: the TUI (which holds the panel), the same panel in
/// a window, the helper that gives the keyring the password of the login, and the box that finds
/// a password and copies it.
pub const OWNERS: [&str; 4] = [
    "sysdeck",
    "sysdeck-window",
    "sysdeck-keyring-login",
    "sysdeck-keyring-search",
];

/// The daemon of the session bus, with the owners of the keyring.
pub fn on_the_bus(connection: Connection) -> sysdeck_owners::OnTheBus {
    sysdeck_owners::OnTheBus::new(connection, &OWNERS)
}

#[cfg(test)]
mod tests;
