use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::wire::{PRIORITY_NAME, PRIORITY_PATH};
use sysdeck_priorityd::{reprioritizer::Kernel, service::PriorityService};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = PriorityService::new(Kernel, polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(PRIORITY_NAME)
        .serve_at(PRIORITY_PATH, service)
        .build()
        .await?;
    // Serve until systemd stops the unit.
    std::future::pending::<()>().await;
    Ok(())
}
