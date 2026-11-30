//! Client side of the `sysdeckd` D-Bus API.

use zbus::Connection;

use crate::{
    host::process::ProcessSnapshot, netfilter::Rule, process_wire::SnapshotDto, wire::RuleDto,
};

// The literals must match `wire::{DAEMON_NAME, DAEMON_PATH, FIREWALL_INTERFACE}`:
// the proxy macro only accepts string literals.
#[zbus::proxy(
    interface = "org.sysdeck.Firewall1",
    default_service = "org.sysdeck.Daemon1",
    default_path = "/org/sysdeck/Daemon1"
)]
trait Firewall {
    fn list_rules(&self, interactive: bool) -> zbus::Result<Vec<RuleDto>>;
}

// Same as above: the literals must match `wire::PROCESSES_INTERFACE`.
#[zbus::proxy(
    interface = "org.sysdeck.Processes1",
    default_service = "org.sysdeck.Daemon1",
    default_path = "/org/sysdeck/Daemon1"
)]
trait Processes {
    fn list(&self, interactive: bool) -> zbus::Result<SnapshotDto>;
}

/// Asks `sysdeckd` for every process of the machine. `interactive` lets the service ask
/// the user to authenticate; a periodic read passes `false`.
pub async fn fetch_processes(
    conn: &Connection,
    interactive: bool,
) -> zbus::Result<ProcessSnapshot> {
    let dto = ProcessesProxy::new(conn).await?.list(interactive).await?;
    Ok(dto.into())
}

/// Asks `sysdeckd` for the active firewall rules. `interactive` lets the service ask
/// the user to authenticate; a periodic read passes `false`.
pub async fn fetch_rules(conn: &Connection, interactive: bool) -> zbus::Result<Vec<Rule>> {
    FirewallProxy::new(conn)
        .await?
        .list_rules(interactive)
        .await?
        .into_iter()
        .map(|dto| Rule::try_from(dto).map_err(zbus::Error::Failure))
        .collect()
}
