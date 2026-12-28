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
use sysdeck_core::wire::{SIGNALS_NAME, SIGNALS_PATH};
use sysdeck_signalsd::{service::SignalsService, signaller::Kernel};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-signalsd",
        "The service that signals the processes of other users, on the system bus, asking polkit.",
    );
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = SignalsService::new(Kernel, polkit, WriterJournal::stderr(), std::process::id());
    let _conn = Builder::system()
        .name(SIGNALS_NAME)
        .serve_at(SIGNALS_PATH, service)
        .build()
        .await?;
    // Serve until systemd stops the unit.
    std::future::pending::<()>().await;
    Ok(())
}
