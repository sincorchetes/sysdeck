//! The client of `sysdeck-zfsd`. Every call returns the listing as it is afterwards.

use zbus::{Connection, OwnedFd};

use crate::zfs::{Request, listing::Listing};

// The literals must match `wire::{ZFS_NAME, ZFS_PATH}`.
#[zbus::proxy(
    interface = "org.sysdeck.Zfs1",
    default_service = "org.sysdeck.Zfs1",
    default_path = "/org/sysdeck/Zfs1"
)]
trait Zfs {
    fn run(&self, fields: Vec<String>, interactive: bool) -> zbus::Result<Vec<String>>;

    /// What `run` does for a request that has a passphrase, which comes in a pipe, as a file
    /// descriptor, and is in no message.
    fn run_with_secret(
        &self,
        fields: Vec<String>,
        secret: OwnedFd,
        interactive: bool,
    ) -> zbus::Result<Vec<String>>;
}

/// Asks the service for `request` (`Request::List` to only read) and gives the listing it
/// answers with. `interactive` lets the service ask for the password; it is only true when
/// the request comes from a key press. A passphrase goes in a pipe, not in the message.
pub async fn run_zfs(
    conn: &Connection,
    request: &Request,
    interactive: bool,
) -> zbus::Result<Listing> {
    let zfs = ZfsProxy::new(conn).await?;
    let fields = request.bus_fields();
    let lines = match request.secret() {
        None => zfs.run(fields, interactive).await?,
        Some(secret) => {
            let pipe = secret
                .into_pipe()
                .map_err(|e| zbus::Error::Failure(format!("no pipe for the passphrase: {e}")))?;
            zfs.run_with_secret(fields, pipe.into(), interactive)
                .await?
        }
    };
    Ok(Listing::parse(&lines))
}
