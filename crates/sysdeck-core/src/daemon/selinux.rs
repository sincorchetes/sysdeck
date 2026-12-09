//! The client of `sysdeck-selinuxd`.

use zbus::Connection;

// The literals must match `wire::{SELINUX_NAME, SELINUX_PATH}`.
#[zbus::proxy(
    interface = "org.sysdeck.Selinux1",
    default_service = "org.sysdeck.Selinux1",
    default_path = "/org/sysdeck/Selinux1"
)]
trait Selinux {
    fn set_mode(
        &self,
        enforcing: bool,
        seen_enforcing: bool,
        interactive: bool,
    ) -> zbus::Result<()>;
}

/// Has SELinux enforce (or only log what it would refuse) until the next boot. `seen_enforcing`
/// is the mode the user was looking at when they decided: the service refuses if the live mode is
/// another one by then. `interactive` lets the service ask for the password; it is only true when
/// the request comes from a key press.
pub async fn set_selinux_mode(
    conn: &Connection,
    enforcing: bool,
    seen_enforcing: bool,
    interactive: bool,
) -> zbus::Result<()> {
    let selinux = SelinuxProxy::new(conn).await?;
    selinux
        .set_mode(enforcing, seen_enforcing, interactive)
        .await
}

#[zbus::proxy(
    interface = "org.sysdeck.Selinux1",
    default_service = "org.sysdeck.Selinux1",
    default_path = "/org/sysdeck/Selinux1"
)]
trait SelinuxBooleans {
    fn set_boolean(
        &self,
        name: &str,
        value: bool,
        seen_value: bool,
        interactive: bool,
    ) -> zbus::Result<()>;
}

/// Has a boolean of the SELinux policy hold `value` until the next boot. `seen_value` is the value
/// the user was looking at, which the service checks again. `interactive` lets the service ask for
/// the password; it is only true when the request comes from a key press.
pub async fn set_selinux_boolean(
    conn: &Connection,
    name: &str,
    value: bool,
    seen_value: bool,
    interactive: bool,
) -> zbus::Result<()> {
    SelinuxBooleansProxy::new(conn)
        .await?
        .set_boolean(name, value, seen_value, interactive)
        .await
}
