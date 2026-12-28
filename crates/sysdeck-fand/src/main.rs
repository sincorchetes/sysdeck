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

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use sysdeck_audit::WriterJournal;
use sysdeck_authz::PolkitAuthorizer;
use sysdeck_core::wire::{FANS_NAME, FANS_PATH};
use sysdeck_fand::{
    hardware::{Hardware, Kernel},
    holds::Holds,
    service::FanService,
};
use tokio::signal::unix::{SignalKind, signal};
use zbus::{Connection, connection::Builder};

/// How often the leases are looked at.
const LOOK: Duration = Duration::from_secs(5);

#[tokio::main]
async fn main() -> zbus::Result<()> {
    // `--restore` is what the unit runs when the service ends, however it ended: every fan that
    // was taken goes back to what the chip was doing, then it exits.
    if sysdeck_fand::cli::from_env() == sysdeck_fand::cli::Command::Restore {
        restore();
        return Ok(());
    }
    let holds = Arc::new(Holds::new(Kernel::default()));
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let service = FanService::new(Arc::clone(&holds), polkit, WriterJournal::stderr());
    let _conn = Builder::system()
        .name(FANS_NAME)
        .serve_at(FANS_PATH, service)
        .build()
        .await?;
    let mut stop = signal(SignalKind::terminate())?;
    let mut tick = tokio::time::interval(LOOK);
    loop {
        tokio::select! {
            _ = tick.tick() => { holds.expire(Instant::now()); }
            _ = stop.recv() => break,
        }
    }
    holds.release_all();
    Ok(())
}

/// Gives back every fan that was taken, in this boot, by this service or another run of it.
fn restore() {
    let kernel = Kernel::default();
    for id in kernel.taken() {
        let _ = kernel.apply(&id, sysdeck_core::fan::Control::Automatic);
    }
}
