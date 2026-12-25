//! Who may talk to `org.sysdeck.BackupWatch1`: the programs of sysdeck where the user acts (the rule
//! is `sysdeck-owners`'s) and, of them, these.

use std::sync::Arc;

use sysdeck_owners::{OnTheBus, Probe, ROOT};
use zbus::Connection;

/// The TUI and the window, which hold the panel, and the bar, which has the icon.
pub const OWNERS: [&str; 3] = ["sysdeck", "sysdeck-window", "sysdeck-bar"];

/// The name of the socket of the probe of this service (`sysdeck-owners-backup-watch.socket`).
const SERVICE: &str = "backup-watch";

/// The probe that reads `/proc` for the service, outside the Landlock domain that the service puts
/// itself in and outside its namespace: the unit of the user manager behind the socket, or a child
/// where there is no such unit. It has to start **before** `confine`, and is not restarted if it
/// dies.
pub fn start_probe() -> Arc<Probe> {
    let socket = sysdeck_owners::socket_of(SERVICE);
    Arc::new(Probe::start_through(socket.as_deref(), ROOT, &OWNERS))
}

/// The daemon of the session bus, with the owners of the service.
pub fn on_the_bus(connection: Connection, probe: Arc<Probe>) -> OnTheBus {
    OnTheBus::new(connection, probe)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The unit of the probe says the owners in its own line, which no code reads: this keeps it
    /// from saying other names than the service does.
    const UNIT: &str =
        include_str!("../../../packaging/user/sysdeck-owners-backup-watch@.service.in");
    const SOCKET: &str = include_str!("../../../packaging/user/sysdeck-owners-backup-watch.socket");
    const SERVICE_UNIT: &str =
        include_str!("../../../packaging/user/sysdeck-backup-watch.service.in");

    fn exec_start() -> Vec<&'static str> {
        let line = UNIT
            .lines()
            .find_map(|line| line.strip_prefix("ExecStart="))
            .unwrap_or_default();
        line.split_whitespace().collect()
    }

    #[test]
    fn the_unit_of_the_probe_works_for_this_service_and_names_its_owners() {
        let words = exec_start();
        assert_eq!(
            words.first().copied(),
            Some("@BINDIR@/sysdeck-owners-probe")
        );
        assert_eq!(
            words.get(1..4),
            Some(&["--client", "sysdeck-backup-watch", "0"][..])
        );
        assert_eq!(words.get(4..), Some(&OWNERS[..]));
        assert_eq!(ROOT, 0);
    }

    #[test]
    fn the_socket_is_where_the_service_looks_for_it() {
        let wanted = format!("ListenSequentialPacket=%t/sysdeck-owners/{SERVICE}.sock");
        assert!(SOCKET.lines().any(|line| line == wanted), "{SOCKET}");
        assert!(SOCKET.lines().any(|line| line == "SocketMode=0600"));
        assert!(SOCKET.lines().any(|line| line == "Accept=yes"));
    }

    #[test]
    fn the_service_needs_the_socket_and_the_folder_that_its_unit_makes() {
        let has = |wanted: &str| SERVICE_UNIT.lines().any(|line| line == wanted);
        assert!(has("Requires=sysdeck-owners-backup-watch.socket"));
        assert!(has("StateDirectory=sysdeck"));
        assert!(has("StateDirectoryMode=0700"));
    }

    #[test]
    fn the_owners_are_where_the_user_acts() {
        assert_eq!(OWNERS, ["sysdeck", "sysdeck-window", "sysdeck-bar"]);
    }
}
