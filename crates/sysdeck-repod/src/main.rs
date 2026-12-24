use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::wire::{REPOSITORIES_NAME, REPOSITORIES_PATH};
use sysdeck_repod::{files::Disk, service::RepositoryService};
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-repod",
        "The service that adds and removes package repositories, on the system bus, asking polkit.",
    );
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = RepositoryService::new(Disk::default(), polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(REPOSITORIES_NAME)
        .serve_at(REPOSITORIES_PATH, service)
        .build()
        .await?;
    signal(SignalKind::terminate())?.recv().await;
    Ok(())
}
