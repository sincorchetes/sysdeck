//! Who may talk to `org.sysdeck.Keyring1`: the programs of sysdeck that are installed (the rule
//! is `sysdeck-owners`'s) and, of them, these.

use std::sync::Arc;

use sysdeck_owners::{Probe, ROOT};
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

/// The probe that reads `/proc` for the service, outside the Landlock domain that the service
/// puts itself in. It has to start **before** `confine`, and is not restarted if it dies.
pub fn start_probe() -> Arc<Probe> {
    Arc::new(Probe::start(ROOT, &OWNERS))
}

/// The probe that tells which program a process runs, for the Secret Service: a probe of its own,
/// since it hashes whole files and may take a while, and only if the Secret Service is served.
/// Like the other, it has to start **before** `confine`.
pub fn start_program_probe(secret_service: bool) -> Arc<Probe> {
    Arc::new(if secret_service {
        Probe::start_for_programs()
    } else {
        Probe::gone()
    })
}

/// The daemon of the session bus, with the owners of the keyring.
pub fn on_the_bus(connection: Connection, probe: Arc<Probe>) -> sysdeck_owners::OnTheBus {
    sysdeck_owners::OnTheBus::new(connection, probe)
}

#[cfg(test)]
mod tests;
