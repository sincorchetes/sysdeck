//! The client of `sysdeck-logindd`.

use zbus::Connection;

use crate::{logind_dropin::Dropin, session_power::Action};

// The literals must match `wire::{LOGIND_NAME, LOGIND_PATH}`.
#[zbus::proxy(
    interface = "org.sysdeck.Logind1",
    default_service = "org.sysdeck.Logind1",
    default_path = "/org/sysdeck/Logind1"
)]
trait Logind {
    fn write(
        &self,
        lid: &str,
        lid_on_mains: &str,
        idle: &str,
        idle_minutes: u16,
        interactive: bool,
    ) -> zbus::Result<()>;
}

/// Has logind's drop-in say this. `interactive` lets the service ask for the password; it is
/// only true when the request comes from a key press.
pub async fn write_logind(
    conn: &Connection,
    dropin: &Dropin,
    interactive: bool,
) -> zbus::Result<()> {
    let key = |action: Option<Action>| action.map_or("", Action::key);
    let (idle, minutes) = dropin
        .idle
        .map_or(("", 0), |(action, minutes)| (action.key(), minutes));
    LogindProxy::new(conn)
        .await?
        .write(
            key(dropin.lid),
            key(dropin.lid_on_mains),
            idle,
            minutes,
            interactive,
        )
        .await
}
