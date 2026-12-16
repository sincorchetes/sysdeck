//! The indicator against NetworkManager. Each thing it does is written against a
//! `NetworkManager` (the functions that end in `_on`), which the tests give one on a private
//! bus; what the bar calls only opens a connection to the system bus and blocks on one of those.

use std::future::Future;

use sysdeck_core::dbus::blocking::{block, or_forget, settle, system};
use tokio::sync::mpsc;

use super::{Pin, Status, Toggled, View, plan, view_of};
use crate::nm::NetworkManager;

/// Runs `work` with NetworkManager on the connection to the system bus that the process
/// shares. Blocks.
fn on_system<T, F: Future<Output = T>>(work: impl FnOnce(NetworkManager) -> F) -> Option<T> {
    block(async { Some(work(NetworkManager::new(system().await?)).await) }).flatten()
}

async fn read_on(nm: &NetworkManager) -> Option<View> {
    view_of(&or_forget(nm.snapshot().await)?)
}

async fn status_on(nm: &NetworkManager) -> Option<Status> {
    or_forget(nm.status().await)?
}

async fn toggle_on(nm: &NetworkManager, pin: &Pin) -> Toggled {
    let Ok(now) = nm.snapshot().await else {
        return Toggled::Failed;
    };
    match plan(&now, pin) {
        Ok(command) if nm.run(&command).await.is_ok() => Toggled::Done,
        Ok(_) => Toggled::Failed,
        Err(why) => why,
    }
}

/// Sends `()` when a VPN may have come up or gone down, or been saved or deleted, at most
/// once for each `SETTLE`, until the receiver is gone or the connection is lost.
async fn follow_on(nm: &NetworkManager, events: &mpsc::Sender<()>) {
    if let Ok(changes) = nm.status_changes().await {
        settle(Box::pin(changes), events).await;
    }
}

/// The saved VPNs and which are up, now: what the menu shows when it is opened.
pub fn read() -> Option<View> {
    on_system(|nm| async move { read_on(&nm).await }).flatten()
}

/// Whether a VPN is up now, which is all the icon shows: `None` when none is saved.
pub fn status() -> Option<Status> {
    on_system(|nm| async move { status_on(&nm).await }).flatten()
}

/// Sends `()` when a VPN may have changed, until the receiver is gone or the connection is
/// lost. Blocks.
pub fn follow(events: &mpsc::Sender<()>) {
    on_system(|nm| async move { follow_on(&nm, events).await });
}

/// Brings the VPN `pin` stands for up, or down if it was up, if it is still what the user saw.
pub fn toggle(pin: &Pin) -> Toggled {
    on_system(|nm| async move { toggle_on(&nm, pin).await }).unwrap_or(Toggled::Failed)
}

#[cfg(test)]
mod tests;
