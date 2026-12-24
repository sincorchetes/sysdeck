use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::wire::{GROUPS_NAME, GROUPS_PATH};
use sysdeck_groupd::{files::Disk, service::GroupService};
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-groupd",
        "The service that creates and deletes groups and changes who is in them, on the system bus.",
    );
    let disk = Disk::default();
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
