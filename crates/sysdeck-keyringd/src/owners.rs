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

/// The executables that the probe of programs tells as installed by root, apart from telling
/// which program any process runs: the prompter, whose answer to "may this program?" is kept. It
/// is not an owner, and the probe of the owners does not know it.
pub const ASKED: [&str; 1] = [crate::prompt::PROGRAM];

/// The names of the sockets of the two probes of this service (`sysdeck-owners-keyringd.socket`
/// and `sysdeck-owners-keyringd-programs.socket`).
const OWNERS_SERVICE: &str = "keyringd";
const PROGRAMS_SERVICE: &str = "keyringd-programs";

/// The probe that reads `/proc` for the service, outside the Landlock domain that the service
/// puts itself in and outside its namespace: the unit of the user manager behind the socket, or a
/// child where there is no such unit. It has to start **before** `confine`, and is not restarted
/// if it dies.
pub fn start_probe() -> Arc<Probe> {
    let socket = sysdeck_owners::socket_of(OWNERS_SERVICE);
    Arc::new(Probe::start_through(socket.as_deref(), ROOT, &OWNERS))
}

/// The probe that tells which program a process runs, for the Secret Service: a probe of its own,
/// since it hashes whole files and may take a while, and only if the Secret Service is served.
/// Like the other, it is the unit behind its socket or a child, and has to start **before**
/// `confine`.
pub fn start_program_probe(secret_service: bool) -> Arc<Probe> {
    Arc::new(if secret_service {
        let socket = sysdeck_owners::socket_of(PROGRAMS_SERVICE);
        Probe::start_through_for_programs(socket.as_deref(), &ASKED)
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
