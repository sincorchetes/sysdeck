//! Who may ask the agent to authenticate: only the current owner of polkit's name.
//!
//! The bus policy decides who may send to the agent; this is the second check. A program
//! that could reach the agent would otherwise show a false request for a password. The rule
//! itself is `sysdeck_core::dbus::owner`'s.

pub use sysdeck_core::dbus::owner::Refused;
use sysdeck_core::dbus::owner::require_owner;
use zbus::{Connection, names::UniqueName};

/// The well-known name of polkit on the system bus.
pub const POLKIT_NAME: &str = "org.freedesktop.PolicyKit1";

/// Accepts the call only when `sender` is the unique name that owns [`POLKIT_NAME`] now.
pub async fn require_polkit(
    conn: &Connection,
    sender: Option<&UniqueName<'_>>,
) -> Result<(), Refused> {
    require_owner(conn, sender, POLKIT_NAME).await
}
