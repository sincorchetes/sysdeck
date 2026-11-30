use sysdeck_core::wire::{DAEMON_NAME, DAEMON_PATH};
use sysdeckd::{netlink::NftablesNetlink, polkit::PolkitAuthorizer, service::FirewallService};
use tokio::runtime::Handle;
use zbus::{Connection, connection::Builder};

#[tokio::main]
async fn main() -> zbus::Result<()> {
    let polkit = PolkitAuthorizer::new(Connection::system().await?);
    let _conn = Builder::system()
        .name(DAEMON_NAME)
        .serve_at(
            DAEMON_PATH,
            FirewallService::new(NftablesNetlink::new(Handle::current()), polkit),
        )
        .build()
        .await?;
    // Serve until systemd stops the unit.
    std::future::pending::<()>().await;
    Ok(())
}
