//! The indicator against NetworkManager. Each thing it does is written against a
//! `NetworkManager` (the functions that end in `_on`), which the tests give one on a private
//! bus; what the bar calls only opens a connection to the system bus and blocks on one of those.

use std::{future::Future, time::Duration};

use futures_util::{FutureExt, Stream, StreamExt};
use sysdeck_core::dbus::blocking::{block, forget, system};
use tokio::sync::mpsc;

use super::{Joined, Pin, Status, View, plan, status_of, view_of};
use crate::nm::{Command, NetworkManager};

/// How long a change waits for the ones that follow it, so a burst is read once.
const SETTLE: Duration = Duration::from_millis(500);

/// Runs `work` with NetworkManager on the connection to the system bus that the process
/// shares. Blocks.
fn on_system<T, F: Future<Output = T>>(work: impl FnOnce(NetworkManager) -> F) -> Option<T> {
    block(async { Some(work(NetworkManager::new(system().await?)).await) }).flatten()
}

/// What was read, or `None` and the shared connection forgotten, so the next call makes a new
/// one.
fn or_forget<T, E>(read: Result<T, E>) -> Option<T> {
    let read = read.ok();
    if read.is_none() {
        forget();
    }
    read
}

async fn read_on(nm: &NetworkManager) -> Option<View> {
    view_of(&or_forget(nm.snapshot().await)?)
}

async fn status_on(nm: &NetworkManager) -> Option<Status> {
    status_of(&or_forget(nm.status().await)?)
}

/// The path of the interface, read without the networks and their profiles.
async fn interface_path_on(nm: &NetworkManager) -> Option<String> {
    Some(or_forget(nm.status().await)?.interface?.path)
}

async fn run_on(nm: &NetworkManager, command: &Command) -> bool {
    nm.run(command).await.is_ok()
}

async fn scan_on(nm: &NetworkManager) -> bool {
    match interface_path_on(nm).await {
        Some(interface) => run_on(nm, &Command::Scan { interface }).await,
        None => false,
    }
}

async fn disconnect_on(nm: &NetworkManager) -> bool {
    match interface_path_on(nm).await {
        Some(interface) => run_on(nm, &Command::Disconnect { interface }).await,
        None => false,
    }
}

async fn connect_on(nm: &NetworkManager, pin: &Pin) -> Joined {
    let Some(now) = or_forget(nm.snapshot().await) else {
        return Joined::Failed;
    };
    match plan(&now, pin) {
        Ok(command) if run_on(nm, &command).await => Joined::Done,
        Ok(_) => Joined::Failed,
        Err(why) => why,
    }
}

/// Sends `()` when the radio or the link may have changed, at most once for each [`SETTLE`],
/// until the receiver is gone or the connection is lost.
async fn follow_on(nm: &NetworkManager, events: &mpsc::Sender<()>) {
    if let Ok(changes) = nm.status_changes().await {
        settle(Box::pin(changes), events).await;
    }
}

/// Tells `events` of `changes`, once for each burst of them.
async fn settle<T>(mut changes: impl Stream<Item = T> + Unpin, events: &mpsc::Sender<()>) {
    while !events.is_closed() && changes.next().await.is_some() {
        tokio::time::sleep(SETTLE).await;
        while changes.next().now_or_never().flatten().is_some() {}
        // A full queue already has a reading coming.
        let _ = events.try_send(());
    }
}

/// The radio, the link and the networks in range now: what the menu shows when it is opened.
pub fn read() -> Option<View> {
    on_system(|nm| async move { read_on(&nm).await }).flatten()
}

/// The radio and the link now, which is all the icon shows: a few calls, whatever the number
/// of networks in range.
pub fn status() -> Option<Status> {
    on_system(|nm| async move { status_on(&nm).await }).flatten()
}

/// Sends `()` when the radio or the link may have changed, until the receiver is gone or the
/// connection is lost. Blocks.
pub fn follow(events: &mpsc::Sender<()>) {
    on_system(|nm| async move { follow_on(&nm, events).await });
}

/// Turns the radio on or off.
pub fn set_radio(on: bool) -> bool {
    on_system(|nm| async move { run_on(&nm, &Command::Radio { on }).await }).unwrap_or(false)
}

/// Looks for networks again.
pub fn scan() -> bool {
    on_system(|nm| async move { scan_on(&nm).await }).unwrap_or(false)
}

/// Leaves the network the interface is on.
pub fn disconnect() -> bool {
    on_system(|nm| async move { disconnect_on(&nm).await }).unwrap_or(false)
}

/// Joins the network `pin` stands for, if it is still what the user saw.
pub fn connect(pin: &Pin) -> Joined {
    on_system(|nm| async move { connect_on(&nm, pin).await }).unwrap_or(Joined::Failed)
}

#[cfg(test)]
mod tests;
