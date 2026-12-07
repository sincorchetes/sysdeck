//! The client of `sysdeck-groupd`.

use zbus::Connection;

// The literals must match `wire::{GROUPS_NAME, GROUPS_PATH}`.
#[zbus::proxy(
    interface = "org.sysdeck.Groups1",
    default_service = "org.sysdeck.Groups1",
    default_path = "/org/sysdeck/Groups1"
)]
trait Groups {
    fn create_group(&self, name: &str, interactive: bool) -> zbus::Result<()>;
    fn delete_group(&self, name: &str, interactive: bool) -> zbus::Result<()>;
    fn add_member(&self, group: &str, user: &str, interactive: bool) -> zbus::Result<()>;
    fn remove_member(&self, group: &str, user: &str, interactive: bool) -> zbus::Result<()>;
}

/// Asks for a group to be made. `interactive` lets the service ask for the password; it is only
/// true when the request comes from a key press.
pub async fn create_group(conn: &Connection, name: &str, interactive: bool) -> zbus::Result<()> {
    GroupsProxy::new(conn)
        .await?
        .create_group(name, interactive)
        .await
}

/// Asks for a group made here to be deleted.
pub async fn delete_group(conn: &Connection, name: &str, interactive: bool) -> zbus::Result<()> {
    GroupsProxy::new(conn)
        .await?
        .delete_group(name, interactive)
        .await
}

/// Asks for `user` to be put in `group`.
pub async fn add_member(
    conn: &Connection,
    group: &str,
    user: &str,
    interactive: bool,
) -> zbus::Result<()> {
    GroupsProxy::new(conn)
        .await?
        .add_member(group, user, interactive)
        .await
}

/// Asks for `user` to be taken out of `group`.
pub async fn remove_member(
    conn: &Connection,
    group: &str,
    user: &str,
    interactive: bool,
) -> zbus::Result<()> {
    GroupsProxy::new(conn)
        .await?
        .remove_member(group, user, interactive)
        .await
}
