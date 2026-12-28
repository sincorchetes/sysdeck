// What can panic or wrap is refused when the program is built, not found when it runs (L11 of
// `docs/design/security-audit.md`). The tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

use std::error::Error;

use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::wire::{GROUPS_NAME, GROUPS_PATH};
use sysdeck_groupd::{files::Disk, service::GroupService};
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

/// The runtime starts after the service has confined itself (`Disk::confine`): Landlock holds
/// back the thread that asks and the ones it makes afterwards, not those that already run.
fn main() -> Result<(), Box<dyn Error>> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-groupd",
        "The service that creates and deletes groups and changes who is in them, on the system bus.",
    );
    let disk = Disk::default();
    eprintln!("sysdeck-groupd: {}", disk.confine()?);
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(serve(disk))
}

async fn serve(disk: Disk) -> Result<(), Box<dyn Error>> {
    // A change that was cut short is undone before anyone can ask for another.
    if let Err(error) = disk.recover() {
        eprintln!("sysdeck-groupd: could not check for an unfinished change: {error}");
    }
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = GroupService::new(disk, polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(GROUPS_NAME)
        .serve_at(GROUPS_PATH, service)
        .build()
        .await?;
    signal(SignalKind::terminate())?.recv().await;
    Ok(())
}
