//! Who may talk to `org.sysdeck.BackupWatch1`: the programs of sysdeck where the user acts (the rule
//! is `sysdeck-owners`'s) and, of them, these.

use std::sync::Arc;

use sysdeck_owners::{OnTheBus, Probe, ROOT};
use zbus::Connection;

/// The TUI and the window, which hold the panel, and the bar, which has the icon.
pub const OWNERS: [&str; 3] = ["sysdeck", "sysdeck-window", "sysdeck-bar"];

/// The probe that reads `/proc` for the service, outside the Landlock domain that the service puts
/// itself in. It has to start **before** `confine`, and is not restarted if it dies.
pub fn start_probe() -> Arc<Probe> {
    Arc::new(Probe::start(ROOT, &OWNERS))
}

/// The daemon of the session bus, with the owners of the service.
pub fn on_the_bus(connection: Connection, probe: Arc<Probe>) -> OnTheBus {
    OnTheBus::new(connection, probe)
}
