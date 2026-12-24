use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::wire::{GPU_NAME, GPU_PATH};
use sysdeck_gpud::{hardware::Kernel, service::GpuService};
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-gpud",
        "The service that limits the power of a graphics card, on the system bus, asking polkit.",
    );
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = GpuService::new(Kernel::default(), polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(GPU_NAME)
        .serve_at(GPU_PATH, service)
        .build()
        .await?;
    // A limit lives in the card until it is changed or the machine restarts, so there is
    // nothing to give back when the service ends.
    signal(SignalKind::terminate())?.recv().await;
    Ok(())
}
