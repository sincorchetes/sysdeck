//! What locks the keyring without being asked: the time it sits unused, the session being
//! locked, and the machine going to sleep. Each is enough alone (`docs/design/keyring.md`,
//! "Locking").

use std::{sync::Arc, time::Duration};

use futures_util::StreamExt;
use zbus::{Connection, OwnedFd, OwnedObjectPath, Proxy};

use crate::{service::announce, shared::Shared};

const LOGIND: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
/// The least it waits before looking again, so a limit of nothing does not spin.
const LEAST: Duration = Duration::from_millis(50);

/// Locks when nothing was asked for the time. Never returns.
pub async fn follow_idle(shared: Arc<Shared>, session: Connection) {
    loop {
        match shared.due_in() {
            Some(left) => {
                tokio::time::sleep(left.max(LEAST)).await;
                if shared.lock_if_idle() {
                    announce(&session, "Locked").await;
                }
            }
            // Locked, or never: nothing to wait for until it is unlocked.
            None => shared.woke.notified().await,
        }
    }
}

/// Wipes the key when the session is locked and when the machine is about to sleep, until the
/// system bus goes away.
pub async fn follow_logind(
    shared: Arc<Shared>,
    session: Connection,
    system: Connection,
    session_id: Option<String>,
) -> zbus::Result<()> {
    let manager = Proxy::new(&system, LOGIND, MANAGER_PATH, MANAGER).await?;
    let path: OwnedObjectPath = match session_id {
        Some(id) => manager.call("GetSession", &(id,)).await?,
        None => {
            manager
                .call("GetSessionByPID", &(std::process::id(),))
                .await?
        }
    };
    let own = Proxy::new(&system, LOGIND, path, SESSION).await?;
    let mut locks = own.receive_signal("Lock").await?;
    let mut sleeps = manager.receive_signal("PrepareForSleep").await?;
    // Kept so that logind waits for us; let go once the key is wiped.
    let mut hold = Some(delay_sleep(&manager).await?);
    loop {
        tokio::select! {
            Some(_) = locks.next() => wipe(&shared, &session).await,
            Some(signal) = sleeps.next() => {
                let about_to: bool = signal.body().deserialize()?;
                if about_to {
                    wipe(&shared, &session).await;
                    hold.take();
                } else {
                    hold = delay_sleep(&manager).await.ok();
                }
            }
            else => return Ok(()),
        }
    }
}

async fn wipe(shared: &Shared, session: &Connection) {
    if shared.lock() {
        announce(session, "Locked").await;
    }
}

/// Asks logind to wait for us before it sleeps, which is as long as it takes to wipe the key.
async fn delay_sleep(manager: &Proxy<'_>) -> zbus::Result<OwnedFd> {
    let why = "wipes the key of the keyring before the machine sleeps";
    manager
        .call("Inhibit", &("sleep", "sysdeck-keyringd", why, "delay"))
        .await
}

#[cfg(test)]
mod tests;
