use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::wire::{ZFS_NAME, ZFS_PATH};
use sysdeck_zfsd::{service::ZfsService, worker::SocketWorker};
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-zfsd",
        "The service that lists and changes ZFS pools, datasets and snapshots, on the system bus, asking polkit.",
    );
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = ZfsService::new(SocketWorker::system(), polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(ZFS_NAME)
        .serve_at(ZFS_PATH, service)
        .build()
        .await?;
    signal(SignalKind::terminate())?.recv().await;
    Ok(())
}
