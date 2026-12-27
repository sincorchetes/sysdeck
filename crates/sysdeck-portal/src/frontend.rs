//! Who this portal answers. It is the backend of `xdg-desktop-portal`, which is the one that
//! knows which program is asking (it tells sandboxed programs apart and says their name): the
//! interfaces here are for it and for nobody else. On the session bus any program can call
//! them, and one that did would choose the name that the window shows for itself, start the
//! session of another program or close it. So a call is taken only from the connection that
//! holds the name of the frontend now.

use sysdeck_core::dbus::owner::{Refused, require_owner};
use zbus::{Connection, message::Header};

/// The name `xdg-desktop-portal` holds on the session bus.
pub const FRONTEND: &str = "org.freedesktop.portal.Desktop";

/// Whether the call comes from the frontend. One that does not is said in the journal.
pub(crate) async fn is_frontend(connection: &Connection, header: &Header<'_>) -> bool {
    match require_owner(connection, header.sender(), FRONTEND).await {
        Ok(()) => true,
        Err(Refused(why)) => {
            eprintln!("xdg-desktop-portal-sysdeck: a call that is not the frontend's: {why}");
            false
        }
    }
}
