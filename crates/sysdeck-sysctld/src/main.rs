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
use sysdeck_core::{
    sysctl::FILE_PATH,
    wire::{SYSCTL_NAME, SYSCTL_PATH},
};
use sysdeck_sysctld::service::SysctlService;
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-sysctld",
        "The service that writes kernel settings, on the system bus, asking polkit.",
    );
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = SysctlService::new(FILE_PATH, polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(SYSCTL_NAME)
        .serve_at(SYSCTL_PATH, service)
        .build()
        .await?;
    signal(SignalKind::terminate())?.recv().await;
    Ok(())
}
