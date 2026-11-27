//! Background tasks that feed D-Bus data to the UI loop.

use futures_util::StreamExt;
use sysdeck_core::{
    dbus::ZbusSystemd,
    firewall::{self, Backend},
};
use tokio::sync::mpsc;
use zbus::Connection;

use crate::app::Msg;

/// Sends the firewall status now and again on every state change of its services.
///
/// Reports a failure to the UI as an error status. Returns when the UI is gone.
pub async fn firewall(conn: Connection, tx: mpsc::Sender<Msg>) {
    if let Err(e) = watch_firewall(&ZbusSystemd::new(conn), &tx).await {
        // The receiver is gone only when the UI is shutting down.
        let _ = tx.send(Msg::Firewall(Err(e.to_string()))).await;
    }
}

async fn watch_firewall(client: &ZbusSystemd, tx: &mpsc::Sender<Msg>) -> zbus::Result<()> {
    let units: Vec<_> = Backend::ALL.iter().map(|b| b.unit()).collect();
    // Subscribe before the first load so no change falls between the two.
    let mut changes = client.watch_active_state(&units).await?;
    loop {
        let status = firewall::load(client).await?;
        if tx.send(Msg::Firewall(Ok(status))).await.is_err() {
            return Ok(());
        }
        if changes.next().await.is_none() {
            return Ok(());
        }
    }
}
