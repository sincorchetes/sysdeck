use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::wire::{SELINUX_NAME, SELINUX_PATH};
use sysdeck_selinuxd::{enforcer::Kernel, service::SelinuxService};
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-selinuxd",
        "The service that switches SELinux between enforcing and permissive, on the system bus, asking polkit.",
    );
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = SelinuxService::new(Kernel::system(), polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(SELINUX_NAME)
        .serve_at(SELINUX_PATH, service)
        .build()
        .await?;
    signal(SignalKind::terminate())?.recv().await;
    Ok(())
}
