//! What locks the keyring without being asked: the time it sits unused, the session being
//! locked, and the machine going to sleep. Each is enough alone (`docs/design/keyring.md`,
//! "Locking").

use std::{sync::Arc, time::Duration};

use futures_util::StreamExt;
use zbus::{Connection, MatchRule, MessageStream, OwnedFd, OwnedObjectPath, Proxy, message::Type};

use crate::{service::announce, shared::Shared};

const LOGIND: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
const USER: &str = "org.freedesktop.login1.User";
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

/// Wipes the key when a session of the user is locked and when the machine is about to sleep,
/// until the system bus goes away.
///
/// A service of the user is not in any session (it lives in `user@.service`), so the session
/// is not asked for by the process: the `Lock` signal of **every** session is heard, and it is
/// acted on when the session is one of the user's.
pub async fn follow_logind(
    shared: Arc<Shared>,
    session: Connection,
    system: Connection,
    uid: u32,
) -> zbus::Result<()> {
    let manager = Proxy::new(&system, LOGIND, MANAGER_PATH, MANAGER).await?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(LOGIND)
        .interface(SESSION)
        .member("Lock")
        .build()?;
    let mut locks = at(
        "listen for Lock",
        MessageStream::for_match_rule(rule, &system, None).await,
    )?;
    let mut sleeps = at(
        "listen for PrepareForSleep",
        manager.receive_signal("PrepareForSleep").await,
    )?;
    // Kept so that logind waits for us; let go once the key is wiped.
    let mut hold = Some(at("take the inhibitor", delay_sleep(&manager).await)?);
    loop {
        tokio::select! {
            Some(Ok(signal)) = locks.next() => {
                let from = signal.header().path().map(ToString::to_string);
                if is_ours(&manager, &system, uid, from.as_deref()).await {
                    wipe(&shared, &session).await;
                }
            }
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

/// Whether the session at `path` is one of the user's. When that cannot be found out it is taken
/// as theirs: locking too much is the safe mistake.
async fn is_ours(manager: &Proxy<'_>, system: &Connection, uid: u32, path: Option<&str>) -> bool {
    let Some(path) = path else { return true };
    let Ok(user) = manager
        .call::<_, _, OwnedObjectPath>("GetUser", &(uid,))
        .await
    else {
        return true;
    };
    let Ok(user) = Proxy::new(system, LOGIND, user, USER).await else {
        return true;
    };
    match user
        .get_property::<Vec<(String, OwnedObjectPath)>>("Sessions")
        .await
    {
        Ok(sessions) => sessions.iter().any(|(_, own)| own.as_str() == path),
        Err(_) => true,
    }
}

/// An error that says which step it came from, for the journal.
fn at<T>(step: &str, result: zbus::Result<T>) -> zbus::Result<T> {
    result.map_err(|error| zbus::Error::Failure(format!("could not {step}: {error}")))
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
