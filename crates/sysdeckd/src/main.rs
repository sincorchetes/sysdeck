use sysdeck_core::wire::{DAEMON_NAME, DAEMON_PATH};
use sysdeckd::{netlink::NftablesNetlink, service::FirewallService};
use tokio::runtime::Handle;
use zbus::connection::Builder;

#[tokio::main]
async fn main() -> zbus::Result<()> {
    let _conn = Builder::system()
        .name(DAEMON_NAME)
        .serve_at(
            DAEMON_PATH,
            FirewallService::new(NftablesNetlink::new(Handle::current())),
        )
        .build()
        .await?;
    // Serve until systemd stops the unit.
    std::future::pending::<()>().await;
    Ok(())
}
