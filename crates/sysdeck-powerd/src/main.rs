use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::wire::{POWER_NAME, POWER_PATH};
use sysdeck_powerd::{applier::Kernel, service::PowerService};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-powerd",
        "The service that applies a power profile, on the system bus, asking polkit.",
    );
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = PowerService::new(Kernel::default(), polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(POWER_NAME)
        .serve_at(POWER_PATH, service)
        .build()
        .await?;
    // Serve until systemd stops the unit.
    std::future::pending::<()>().await;
    Ok(())
}
