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

use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::wire::{DAEMON_NAME, DAEMON_PATH};
use sysdeckd::{
    netlink::NftablesNetlink, process_service::ProcessesService, processes::ProcFs,
    service::FirewallService,
};
use tokio::runtime::Handle;
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeckd",
        "The system service of sysdeck for management, information and debugging, on the system bus.",
    );
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let _conn = Builder::system()
        .name(DAEMON_NAME)
        .serve_at(
            DAEMON_PATH,
            FirewallService::new(NftablesNetlink::new(Handle::current()), polkit.clone()),
        )
        .serve_at(
            DAEMON_PATH,
            ProcessesService::new(ProcFs::new(Handle::current()), polkit),
        )
        .build()
        .await?;
    // Serve until systemd stops the unit.
    std::future::pending::<()>().await;
    Ok(())
}
