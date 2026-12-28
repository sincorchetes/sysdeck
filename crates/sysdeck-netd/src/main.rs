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

use std::time::Duration;

use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::{
    netplan::CONFIRM_SECONDS,
    wire::{NETWORK_NAME, NETWORK_PATH},
};
use sysdeck_netd::{apply::Systemd, files::Disk, service::NetworkService, trial::Trial};
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-netd",
        "The service that changes netplan, on the system bus, asking polkit.",
    );
    let disk = Disk::new("/etc/netplan", "/var/lib/sysdeck-net");
    let system = Connection::system().await?;
    let window = Duration::from_secs(u64::from(CONFIRM_SECONDS));
    let trial = Trial::new(disk, Systemd(system.clone()), window);
    // A change that was never confirmed is undone before anyone can ask for another.
    if let Err(error) = trial.recover().await {
        eprintln!("sysdeck-netd: could not put the network back: {error:?}");
    }
    let polkit = PolkitAuthorizer::new(system);
    let service = NetworkService::new(trial.clone(), polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(NETWORK_NAME)
        .serve_at(NETWORK_PATH, service)
        .build()
        .await?;
    signal(SignalKind::terminate())?.recv().await;
    if let Err(error) = trial.recover().await {
        eprintln!("sysdeck-netd: could not put the network back: {error:?}");
    }
    Ok(())
}
