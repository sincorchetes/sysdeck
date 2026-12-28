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

use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_backupd::{
    restore_service::RestoreService, restores::LocalRestores, runs::Local, service::BackupsService,
};
use sysdeck_core::backups::{BACKUPS_NAME, BACKUPS_PATH};
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-backupd",
        "The service of the system backups: it asks polkit, checks the volume and tells a run to begin, and restores for the person who asks, on the system bus.",
    );
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let runs = BackupsService::new(Local::system(), polkit.clone(), WriterJournal::stderr());
    let restore = RestoreService::new(LocalRestores::system(), polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(BACKUPS_NAME)
        .serve_at(BACKUPS_PATH, runs)
        .serve_at(BACKUPS_PATH, restore)
        .build()
        .await?;
    signal(SignalKind::terminate())?.recv().await;
    Ok(())
}
