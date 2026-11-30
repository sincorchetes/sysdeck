//! Client side of the `sysdeckd` D-Bus API.

use zbus::Connection;

use crate::{netfilter::Rule, wire::RuleDto};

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
