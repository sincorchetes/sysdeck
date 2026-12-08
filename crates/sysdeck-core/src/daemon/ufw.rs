//! The client of `sysdeck-ufwd`. Every call returns the rules as they are afterwards.

use zbus::Connection;

use crate::ufw::NewRule;

// The literals must match `wire::{UFW_NAME, UFW_PATH}`.
#[zbus::proxy(
    interface = "org.sysdeck.Ufw1",
    default_service = "org.sysdeck.Ufw1",
    default_path = "/org/sysdeck/Ufw1"
)]
trait Ufw {
    fn list_rules(&self, interactive: bool) -> zbus::Result<Vec<String>>;
    fn add_rule(
        &self,
        action: &str,
        direction: &str,
        port: &str,
        protocol: &str,
        from: &str,
        interactive: bool,
    ) -> zbus::Result<Vec<String>>;
    fn delete_rule(&self, rule: &str, interactive: bool) -> zbus::Result<Vec<String>>;
}

/// The rules of ufw. `interactive` lets the service ask for the password; it is only true when
/// the request comes from a key press.
pub async fn list_ufw_rules(conn: &Connection, interactive: bool) -> zbus::Result<Vec<String>> {
    UfwProxy::new(conn).await?.list_rules(interactive).await
}

pub async fn add_ufw_rule(
    conn: &Connection,
    rule: &NewRule,
    interactive: bool,
) -> zbus::Result<Vec<String>> {
    let [action, direction, port, protocol, from] = rule.words();
    let ufw = UfwProxy::new(conn).await?;
    ufw.add_rule(&action, &direction, &port, &protocol, &from, interactive)
        .await
}

pub async fn delete_ufw_rule(
    conn: &Connection,
    rule: &str,
    interactive: bool,
) -> zbus::Result<Vec<String>> {
    let ufw = UfwProxy::new(conn).await?;
    ufw.delete_rule(rule, interactive).await
}
