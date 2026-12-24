use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::{
    logind_dropin::FILE_PATH,
    wire::{LOGIND_NAME, LOGIND_PATH},
};
use sysdeck_logindd::service::LogindService;
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-logindd",
        "The service that writes the drop-in of logind, on the system bus, asking polkit.",
    );
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = LogindService::new(FILE_PATH, polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(LOGIND_NAME)
        .serve_at(LOGIND_PATH, service)
        .build()
        .await?;
    signal(SignalKind::terminate())?.recv().await;
    Ok(())
}
