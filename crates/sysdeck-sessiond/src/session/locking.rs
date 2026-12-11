//! The two ways of locking the screen: starting the unit of the desktop on niri, or asking
//! logind, which is what `sysdeck-wm` listens to. Both answer once the screen is locked.

use std::time::Duration;

use futures_util::StreamExt;
use zbus::{Connection, OwnedObjectPath};

use super::{LOGIN, SYSTEMD, SYSTEMD_MANAGER, SYSTEMD_PATH, login, proxy};

/// The user unit that locks the screen; it is ready once the screen is locked.
pub const LOCK_UNIT: &str = "sysdeck-lock.service";
const SESSION: &str = "org.freedesktop.login1.Session";
/// Less than the 5 seconds logind waits for a delay lock by default.
const LOCK_PATIENCE: Duration = Duration::from_secs(4);
const ASK_AGAIN: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Locker {
    #[default]
    Unit,
    /// The session of logind that is asked to lock.
    Logind { session: String },
}

impl Locker {
    /// `way` is what the unit of this service says; `session`, `XDG_SESSION_ID`.
    pub fn chosen(way: Option<&str>, session: Option<String>) -> Self {
        match (way, session) {
            (Some("logind"), Some(session)) => Self::Logind { session },
            _ => Self::Unit,
        }
    }

    pub(super) async fn lock(&self, system: &Connection, user: &Connection) -> zbus::Result<()> {
        let locked = async {
            match self {
                Self::Unit => start_unit(user).await,
                Self::Logind { session } => ask_logind(system, session).await,
            }
        };
        tokio::time::timeout(LOCK_PATIENCE, locked)
            .await
            .unwrap_or_else(|_| Err(failure("locking took too long")))
    }
}

/// Starts the lock unit and waits until systemd says how it went.
async fn start_unit(user: &Connection) -> zbus::Result<()> {
    let systemd = proxy(user, SYSTEMD, SYSTEMD_PATH, SYSTEMD_MANAGER).await?;
    // Without a subscription systemd announces nothing; a second one is refused.
    let _ = systemd.call_method("Subscribe", &()).await;
    let mut removed = systemd.receive_signal("JobRemoved").await?;
    let job: OwnedObjectPath = systemd.call("StartUnit", &(LOCK_UNIT, "replace")).await?;
    while let Some(signal) = removed.next().await {
        let (_, path, _, result): (u32, OwnedObjectPath, String, String) =
            signal.body().deserialize()?;
        if path == job {
            return match result.as_str() {
                "done" => Ok(()),
                _ => Err(failure(&format!("locking: {result:.20}"))),
            };
        }
    }
    Err(failure("locking: no answer"))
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
