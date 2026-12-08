//! The client of `sysdeck-netd`.

use zbus::Connection;

use crate::netplan::{Change, Interface, Section, decode_ip};

type Row = (String, String, String, bool, Vec<String>, Vec<String>);

// The literals must match `wire::{NETWORK_NAME, NETWORK_PATH}`.
#[zbus::proxy(
    interface = "org.sysdeck.Network1",
    default_service = "org.sysdeck.Network1",
    default_path = "/org/sysdeck/Network1"
)]
trait Network {
    fn interfaces(&self, interactive: bool) -> zbus::Result<Vec<Row>>;
    fn apply(&self, verb: &str, words: &[String], interactive: bool) -> zbus::Result<u32>;
    fn confirm(&self) -> zbus::Result<()>;
    fn revert(&self) -> zbus::Result<()>;
}

/// The interfaces netplan declares; one the panel could not understand is left out.
/// `interactive` lets the service ask for the password: only true from a key press.
pub async fn netplan_interfaces(
    conn: &Connection,
    interactive: bool,
) -> zbus::Result<Vec<Interface>> {
    let rows = NetworkProxy::new(conn)
        .await?
        .interfaces(interactive)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(name, section, file, enabled, over, ip)| {
            Some(Interface {
                name,
                section: Section::ALL.into_iter().find(|s| s.key() == section)?,
                file,
                enabled,
                over,
                ip: decode_ip(&ip).unwrap_or_default(),
            })
        })
        .collect())
}

/// Applies a change and returns the seconds there are to confirm it.
pub async fn apply_netplan(
    conn: &Connection,
    change: &Change,
    interactive: bool,
) -> zbus::Result<u32> {
    let (verb, words) = change.encode();
    let network = NetworkProxy::new(conn).await?;
    network.apply(verb, &words, interactive).await
}

pub async fn confirm_netplan(conn: &Connection) -> zbus::Result<()> {
    NetworkProxy::new(conn).await?.confirm().await
}

pub async fn revert_netplan(conn: &Connection) -> zbus::Result<()> {
    NetworkProxy::new(conn).await?.revert().await
}
