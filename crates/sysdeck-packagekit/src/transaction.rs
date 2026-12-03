//! One transaction of PackageKit: made, listened to, called and read until it finishes.
//!
//! PackageKit works with a transaction object for each request. The answer is not the return of
//! the call but signals of that object (`Package`, `Details`, `ErrorCode`, `Finished`...), so the
//! signals are subscribed to **before** the call is made, and nothing is sent to an object that
//! PackageKit did not give. Everything that comes back is untrusted: it is cleaned, cut and
//! counted before it is kept, and a transaction that says nothing for too long is given up.

use std::{sync::Arc, time::Duration};

use futures_util::StreamExt;
use tokio::{
    sync::{Notify, mpsc},
    time::Instant,
};
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Proxy, message::Type,
    zvariant::DynamicType,
};

use crate::{
    error::Error,
    model::{
        Details, Exit, Info, MAX_LONG, MAX_PACKAGES, MAX_SUMMARY, MAX_URL, MAX_URLS, Package,
        PackageId, Progress, Restart, Status, UpdateDetail, clean,
    },
};

const SERVICE: &str = "org.freedesktop.PackageKit";
const MANAGER_PATH: &str = "/org/freedesktop/PackageKit";
const MANAGER: &str = "org.freedesktop.PackageKit";
const TRANSACTION: &str = "org.freedesktop.PackageKit.Transaction";

/// What a transaction answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collected {
    pub packages: Vec<Package>,
    pub details: Vec<(Option<PackageId>, Details)>,
    pub updates: Vec<UpdateDetail>,
    /// The worst restart that a package asked for.
    pub restart: Restart,
    /// The error PackageKit reported, as its code and its words.
    pub error: Option<(u32, String)>,
    pub exit: Exit,
}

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
    /// Where progress goes, if anyone wants it.
    pub progress: Option<mpsc::UnboundedSender<Progress>>,
    /// Asked to stop the transaction.
    pub cancel: Option<Arc<Notify>>,
}

fn text(value: &OwnedVariant) -> String {
    <&str>::try_from(value)
        .map(str::to_owned)
        .unwrap_or_default()
}

fn number(value: &OwnedVariant) -> u64 {
    u64::try_from(value)
        .or_else(|_| u32::try_from(value).map(u64::from))
        .unwrap_or(0)
}

fn urls(list: Vec<String>) -> Vec<String> {
    list.into_iter()
        .take(MAX_URLS)
        .map(|u| clean(&u, MAX_URL, false))
        .collect()
}

/// A package from its three fields, if its id is one.
fn package(info: u32, id: &str, summary: &str) -> Option<Package> {
    Some(Package {
        info: Info::of(info),
        id: PackageId::parse(id)?,
        summary: clean(summary, MAX_SUMMARY, false),
    })
}

type UpdateWire = (
    String,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    u32,
    String,
    String,
    u32,
    String,
    String,
);

fn update_detail(wire: UpdateWire) -> UpdateDetail {
    let (id, _, _, _, bugs, cves, restart, text, changelog, _, issued, updated) = wire;
    UpdateDetail {
        id: PackageId::parse(&id),
        text: clean(&text, MAX_LONG, true),
        changelog: clean(&changelog, MAX_LONG, true),
        restart: Restart::of(restart),
        issued: clean(&issued, 40, false),
        updated: clean(&updated, 40, false),
        cves: urls(cves),
        bugs: urls(bugs),
    }
}

fn details_of(
    dict: std::collections::HashMap<String, OwnedVariant>,
) -> (Option<PackageId>, Details) {
    let get = |key: &str| dict.get(key).map(text).unwrap_or_default();
    (
        PackageId::parse(&get("package-id")),
        Details {
            summary: clean(&get("summary"), MAX_SUMMARY, false),
            description: clean(&get("description"), MAX_LONG, true),
            license: clean(&get("license"), 80, false),
            url: clean(&get("url"), MAX_URL, false),
            size: dict.get("size").map(number).unwrap_or(0),
        },
    )
}

impl Collected {
    fn new() -> Self {
        Self {
            packages: vec![],
            details: vec![],
            updates: vec![],
            restart: Restart::None,
            error: None,
            exit: Exit::Failed,
        }
    }

    fn add_package(&mut self, found: Option<Package>) {
        if let Some(p) = found
            && self.packages.len() < MAX_PACKAGES
        {
            self.packages.push(p);
        }
    }

    /// Takes in one signal of the transaction. Returns whether it was the last.
    fn take(&mut self, member: &str, message: &zbus::Message, progress: &mut Progress) -> bool {
        let body = message.body();
        match member {
            "Package" => {
                if let Ok((info, id, summary)) = body.deserialize::<(u32, String, String)>() {
                    self.add_package(package(info, &id, &summary));
                }
            }
            "Packages" => {
                if let Ok(list) = body.deserialize::<Vec<(u32, String, String)>>() {
                    for (info, id, summary) in list {
                        self.add_package(package(info, &id, &summary));
                    }
                }
            }
            "Details" => {
                if let Ok(dict) =
                    body.deserialize::<std::collections::HashMap<String, OwnedVariant>>()
                {
                    self.details.push(details_of(dict));
                }
            }
            "UpdateDetail" => {
                if let Ok(wire) = body.deserialize::<UpdateWire>() {
                    self.updates.push(update_detail(wire));
                }
            }
            "UpdateDetails" => {
                if let Ok(list) = body.deserialize::<Vec<UpdateWire>>() {
                    self.updates.extend(list.into_iter().map(update_detail));
                }
            }
            "RequireRestart" => {
                if let Ok((kind, _)) = body.deserialize::<(u32, String)>() {
                    self.restart = self.restart.max(Restart::of(kind));
                }
            }
            "ErrorCode" => {
                if let Ok((code, details)) = body.deserialize::<(u32, String)>() {
                    self.error = Some((code, clean(&details, 400, false)));
                }
            }
            "Finished" => {
                if let Ok((exit, _)) = body.deserialize::<(u32, u32)>() {
                    self.exit = Exit::of(exit);
                }
                return true;
            }
            "Destroy" => return true,
            "PropertiesChanged" => {
                if let Ok((_, changed, _)) = body.deserialize::<(
                    String,
                    std::collections::HashMap<String, OwnedVariant>,
                    Vec<String>,
                )>() {
                    if let Some(status) = changed.get("Status") {
                        progress.status = Status::of(u32::try_from(status).unwrap_or(0));
                    }
                    if let Some(percent) = changed.get("Percentage") {
                        progress.percent = u8::try_from(number(percent)).ok().filter(|p| *p <= 100);
                    }
                }
            }
            _ => {}
        }
        false
    }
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
                let last = collected.take(&member, &message, &mut progress);
                if progress != before
                    && let Some(sender) = &options.progress
                {
                    let _ = sender.send(progress);
                }
                if last {
                    return Ok(collected);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
