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
