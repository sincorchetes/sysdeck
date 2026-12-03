//! One transaction of PackageKit: made, listened to, called and read until it finishes.
//!
//! PackageKit works with a transaction object for each request. The answer is not the return of
//! the call but signals of that object (`Package`, `Details`, `ErrorCode`, `Finished`...), so the
//! signals are subscribed to **before** the call is made, and nothing is sent to an object that
//! PackageKit did not give. A transaction that says nothing for too long is given up, and so is
//! one whose daemon left the bus.

use std::{sync::Arc, time::Duration};

use futures_util::StreamExt;
use tokio::{
    sync::{Notify, mpsc},
    time::Instant,
};
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, Proxy, fdo::DBusProxy, message::Type,
    zvariant::DynamicType,
};

use crate::{
    collected::Collected,
    error::Error,
    model::{Package, Progress, Status},
};

const SERVICE: &str = "org.freedesktop.PackageKit";
const MANAGER_PATH: &str = "/org/freedesktop/PackageKit";
const MANAGER: &str = "org.freedesktop.PackageKit";
const TRANSACTION: &str = "org.freedesktop.PackageKit.Transaction";

/// How long a transaction may take, and how long it may say nothing.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub total: Duration,
    pub silence: Duration,
}

impl Limits {
    /// A look at the packages: it should be quick.
    pub const READ: Limits = Limits {
        total: Duration::from_secs(300),
        silence: Duration::from_secs(120),
    };
    /// A change: downloads and installs take as long as they take, but never say nothing for long.
    pub const CHANGE: Limits = Limits {
        total: Duration::from_secs(6 * 3600),
        silence: Duration::from_secs(900),
    };
}

/// What a transaction may be told besides the call.
#[derive(Default)]
pub struct Options {
    /// The user is there to answer a polkit prompt: set only from a key press.
    pub interactive: bool,
    /// Where what happens is told as it happens, if anyone wants it.
    pub events: Option<mpsc::UnboundedSender<Event>>,
    /// Asked to stop the transaction.
    pub cancel: Option<Arc<Notify>>,
}

/// Something a transaction told before it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// What it is doing and how far it has got.
    Progress(Progress),
    /// A package and what is being done to it.
    Package(Package),
}

/// Runs one transaction: `method` with `body` on a new transaction, until it finishes.
pub async fn run<B>(
    connection: &Connection,
    method: &str,
    body: &B,
    options: Options,
    limits: Limits,
) -> Result<Collected, Error>
where
    B: serde::Serialize + DynamicType,
{
    // Heard from before anything is asked, so a daemon that dies is not waited for.
    let mut owners = DBusProxy::new(connection)
        .await?
        .receive_name_owner_changed_with_args(&[(0, SERVICE)])
        .await?;
    let manager = Proxy::new(connection, SERVICE, MANAGER_PATH, MANAGER).await?;
    let path: OwnedObjectPath = manager.call("CreateTransaction", &()).await?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)
        .path(path.as_str())
        .build()?;
    let mut signals = MessageStream::for_match_rule(rule, connection, None).await?;
    let transaction = Proxy::new(connection, SERVICE, path.as_str(), TRANSACTION).await?;
    let hint = format!("interactive={}", options.interactive);
    transaction
        .call::<_, _, ()>("SetHints", &(vec![hint.as_str(), "background=false"],))
        .await?;
    transaction.call::<_, _, ()>(method, body).await?;

    let mut collected = Collected::new();
    let mut progress = Progress {
        status: Status::Waiting,
        percent: None,
    };
    let started = Instant::now();
    let cancelled = async {
        match &options.cancel {
            Some(notify) => notify.notified().await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(cancelled);
    let mut asked_to_cancel = false;
    loop {
        let left = limits.total.saturating_sub(started.elapsed());
        let wait = limits.silence.min(left);
        if wait.is_zero() {
            let _ = transaction.call::<_, _, ()>("Cancel", &()).await;
            return Err(Error::Failed("PackageKit took too long".to_owned()));
        }
        tokio::select! {
            // In this order: what the daemon said before it left is read first.
            biased;
            () = &mut cancelled, if !asked_to_cancel => {
                asked_to_cancel = true;
                let _ = transaction.call::<_, _, ()>("Cancel", &()).await;
            }
            next = tokio::time::timeout(wait, signals.next()) => {
                let message = match next {
                    Ok(Some(Ok(message))) => message,
                    Ok(Some(Err(e))) => return Err(e.into()),
                    Ok(None) => return Err(Error::Failed("the bus closed".to_owned())),
                    Err(_) => {
                        let _ = transaction.call::<_, _, ()>("Cancel", &()).await;
                        return Err(Error::Failed("PackageKit stopped answering".to_owned()));
                    }
                };
                let member = message.header().member().map(ToString::to_string).unwrap_or_default();
                let before = progress;
                let known = collected.packages.len();
                let last = collected.take(&member, &message, &mut progress);
                if let Some(sender) = &options.events {
                    if progress != before {
                        let _ = sender.send(Event::Progress(progress));
                    }
                    for package in &collected.packages[known..] {
                        let _ = sender.send(Event::Package(package.clone()));
                    }
                }
                if last {
                    return Ok(collected);
                }
            }
            Some(change) = owners.next() => {
                if change.args()?.new_owner().is_none() {
                    return Err(Error::Failed("PackageKit stopped while it was working".to_owned()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
