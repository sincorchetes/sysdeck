//! Locking the screen: asking logind to lock the session, which is what `sysdeck-wm` listens
//! to. It answers once the screen is locked.

use std::time::Duration;

use zbus::{Connection, OwnedObjectPath};

use super::{LOGIN, login};

const SESSION: &str = "org.freedesktop.login1.Session";
/// Less than the 5 seconds logind waits for a delay lock by default.
const LOCK_PATIENCE: Duration = Duration::from_secs(4);
const ASK_AGAIN: Duration = Duration::from_millis(100);
/// What logind takes for the session of whoever asks.
const OF_THE_CALLER: &str = "auto";

/// The session of logind that is asked to lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locker {
    session: String,
}

impl Default for Locker {
    fn default() -> Self {
        Self {
            session: OF_THE_CALLER.to_owned(),
        }
    }
}

impl Locker {
    /// `session` is `XDG_SESSION_ID`; without it, the session of this service.
    pub fn of(session: Option<String>) -> Self {
        session
            .filter(|session| !session.is_empty())
            .map_or_else(Self::default, |session| Self { session })
    }

    pub(super) async fn lock(&self, system: &Connection) -> zbus::Result<()> {
        tokio::time::timeout(LOCK_PATIENCE, ask_logind(system, &self.session))
            .await
            .unwrap_or_else(|_| Err(failure("locking took too long")))
    }
}

/// Sends the `Lock` of the session and waits until whoever listens says it is locked.
async fn ask_logind(system: &Connection, id: &str) -> zbus::Result<()> {
    let path: OwnedObjectPath = login(system).await?.call("GetSession", &(id,)).await?;
    let session: zbus::Proxy<'_> = zbus::proxy::Builder::new(system)
        .destination(LOGIN)
        .path(path)
        .interface(SESSION)
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await?;
    session.call_method("Lock", &()).await?;
    while !session.get_property::<bool>("LockedHint").await? {
        tokio::time::sleep(ASK_AGAIN).await;
    }
    Ok(())
}

fn failure(why: &str) -> zbus::Error {
    zbus::Error::Failure(why.to_owned())
}

#[cfg(test)]
mod tests;
