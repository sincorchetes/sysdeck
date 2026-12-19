use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_backupd::{runs::Local, service::BackupsService};
use sysdeck_core::backups::{BACKUPS_NAME, BACKUPS_PATH};
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = BackupsService::new(Local::system(), polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(BACKUPS_NAME)
        .serve_at(BACKUPS_PATH, service)
        .build()
        .await?;
    signal(SignalKind::terminate())?.recv().await;
    Ok(())
}
