//! The client of `sysdeck-zfsd`. Every call returns the listing as it is afterwards.

use zbus::Connection;

use crate::zfs::{Request, listing::Listing};

// The literals must match `wire::{ZFS_NAME, ZFS_PATH}`.
#[zbus::proxy(
    interface = "org.sysdeck.Zfs1",
    default_service = "org.sysdeck.Zfs1",
    default_path = "/org/sysdeck/Zfs1"
)]
trait Zfs {
    fn run(&self, fields: Vec<String>, interactive: bool) -> zbus::Result<Vec<String>>;
}

/// Asks the service for `request` (`Request::List` to only read) and gives the listing it
/// answers with. `interactive` lets the service ask for the password; it is only true when
/// the request comes from a key press.
pub async fn run_zfs(
    conn: &Connection,
    request: &Request,
    interactive: bool,
) -> zbus::Result<Listing> {
    let lines = ZfsProxy::new(conn)
        .await?
        .run(request.fields(), interactive)
        .await?;
    Ok(Listing::parse(&lines))
}
