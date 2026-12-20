//! The backups over `org.sysdeck.Backups1.Restore` on the system bus. The calls say that the person
//! may be asked for a password: the agent of the terminal is the one that asks.

use std::collections::HashMap;

use tokio::sync::OnceCell;
use zbus::Connection;

use crate::{
    client::{Answer, BackupsClient},
    model::{Delivered, Entry, Failure, JobState, Kind, Listing, Pin, Snapshot, Status},
};

/// The interface of the runs, of which the panel reads `Status` and asks `RunSourceNow`.
#[zbus::proxy(
    interface = "org.sysdeck.Backups1",
    default_service = "org.sysdeck.Backups1",
    default_path = "/org/sysdeck/Backups1"
)]
trait Runs {
    fn status(&self, interactive: bool) -> zbus::Result<Vec<String>>;
    fn run_source_now(&self, source: &str, interactive: bool) -> zbus::Result<String>;
}

#[zbus::proxy(
    interface = "org.sysdeck.Backups1.Restore",
    default_service = "org.sysdeck.Backups1",
    default_path = "/org/sysdeck/Backups1"
)]
trait Restore {
    fn list_snapshots(
        &self,
        interactive: bool,
    ) -> zbus::Result<(Vec<(String, i64, String, String, u32)>, bool)>;
    fn list_tree(
        &self,
        snapshot: &str,
        path: &str,
        interactive: bool,
    ) -> zbus::Result<(Vec<(String, u64, String, String)>, bool, u32)>;
    fn start_restore(
        &self,
        snapshot: &str,
        path: &str,
        id: &str,
        interactive: bool,
    ) -> zbus::Result<String>;
    fn restore_status(&self, job: &str) -> zbus::Result<RawStatus>;
    fn cancel_restore(&self, job: &str) -> zbus::Result<String>;
}

/// What `RestoreStatus` says: state, files, bytes, counts, folder and the word of a failure.
type RawStatus = (String, u64, u64, HashMap<String, u64>, String, String);

/// The names of the errors of the service (`sysdeck_core::backups::BACKUPS_ERROR_PREFIX`).
const ERROR_PREFIX: &str = "org.sysdeck.Backups1.Error.";

pub struct DbusClient {
    connection: OnceCell<Connection>,
}

impl DbusClient {
    pub fn system() -> Self {
        Self {
            connection: OnceCell::new(),
        }
    }

    /// Over a connection that is already made (a private bus, in the tests).
    pub fn over(connection: Connection) -> Self {
        Self {
            connection: OnceCell::new_with(Some(connection)),
        }
    }

    async fn proxy(&self) -> Result<RestoreProxy<'_>, Failure> {
        let connection = self
            .connection
            .get_or_try_init(|| async { Connection::system().await })
            .await
            .map_err(failure_of)?;
        RestoreProxy::new(connection).await.map_err(failure_of)
    }
}

impl BackupsClient for DbusClient {
    fn snapshots(&self) -> Answer<'_, Listing<Snapshot>> {
        Box::pin(async move {
            let (rows, truncated) = self
                .proxy()
                .await?
                .list_snapshots(true)
                .await
                .map_err(failure_of)?;
            let rows = rows
                .into_iter()
                .map(|(id, time, host, source, paths)| Snapshot {
                    id,
                    time,
                    host,
                    source,
                    paths,
                })
                .collect();
            Ok(Listing {
                rows,
                truncated,
                hidden: 0,
            })
        })
    }

    fn tree(&self, snapshot: &str, path: &str) -> Answer<'_, Listing<Entry>> {
        let (snapshot, path) = (snapshot.to_owned(), path.to_owned());
        Box::pin(async move {
            let (rows, truncated, hidden) = self
                .proxy()
                .await?
                .list_tree(&snapshot, &path, true)
                .await
                .map_err(failure_of)?;
            let rows = rows
                .into_iter()
                .map(|(kind, size, id, name)| Entry {
                    kind: Kind::from_word(&kind),
                    size,
                    id,
                    name,
                })
                .collect();
            Ok(Listing {
                rows,
                truncated,
                hidden,
            })
        })
    }

    fn start(&self, pin: &Pin) -> Answer<'_, String> {
        let pin = pin.clone();
        Box::pin(async move {
            self.proxy()
                .await?
                .start_restore(&pin.snapshot, &pin.path, &pin.id, true)
                .await
                .map_err(failure_of)
        })
    }

    fn status(&self, job: &str) -> Answer<'_, Status> {
        let job = job.to_owned();
        Box::pin(async move {
            let read = self
                .proxy()
                .await?
                .restore_status(&job)
                .await
                .map_err(failure_of)?;
            Ok(status_of(read))
        })
    }

    fn cancel(&self, job: &str) -> Answer<'_, ()> {
        let job = job.to_owned();
        Box::pin(async move {
            self.proxy()
                .await?
                .cancel_restore(&job)
                .await
                .map_err(failure_of)
                .map(drop)
        })
    }

    fn report(&self) -> Answer<'_, Vec<String>> {
        Box::pin(async move {
            let connection = self
                .connection
                .get_or_try_init(|| async { Connection::system().await })
                .await
                .map_err(failure_of)?;
            RunsProxy::new(connection)
                .await
                .map_err(failure_of)?
                .status(true)
                .await
                .map_err(failure_of)
        })
    }

    fn run_now(&self, source: &str) -> Answer<'_, String> {
        let source = source.to_owned();
        Box::pin(async move {
            let connection = self
                .connection
                .get_or_try_init(|| async { Connection::system().await })
                .await
                .map_err(failure_of)?;
            RunsProxy::new(connection)
                .await
                .map_err(failure_of)?
                .run_source_now(&source, true)
                .await
                .map_err(failure_of)
        })
    }
}

/// What the service says of a job, as the panel knows it. A word that is not one of the five is a
/// service that says what this does not know: it is a failure, not a restore that goes.
fn status_of((word, files, bytes, counts, folder, failure): RawStatus) -> Status {
    let state = match word.as_str() {
        "running" => JobState::Running,
        "cancelling" => JobState::Cancelling,
        "done" => JobState::Done(delivered(&counts, folder)),
        "cancelled" => JobState::Cancelled,
        _ => JobState::Failed(Failure::from_word(&failure)),
    };
    Status {
        state,
        files,
        bytes,
    }
}

fn delivered(counts: &HashMap<String, u64>, folder: String) -> Delivered {
    let count = |key: &str| counts.get(key).copied().unwrap_or(0);
    let adjusted = [
        "links_skipped",
        "specials_skipped",
        "special_bits_cleared",
        "world_write_cleared",
        "xattrs_dropped",
        "names_refused",
    ]
    .iter()
    .map(|key| count(key))
    .fold(0_u64, u64::saturating_add);
    Delivered {
        folders: count("folders"),
        files: count("files"),
        bytes: count("bytes"),
        adjusted,
        folder,
    }
}

/// What an error of the bus means for the person. Only the name of the error is read; its sentence
/// is the service's and is not shown.
pub fn failure_of(error: zbus::Error) -> Failure {
    match &error {
        zbus::Error::MethodError(name, _, _) => failure_named(name.as_str()),
        zbus::Error::FDO(error) => failure_fdo(error),
        zbus::Error::IncorrectType
        | zbus::Error::SignatureMismatch(..)
        | zbus::Error::OutOfBounds => Failure::Failed,
        _ => Failure::Unavailable,
    }
}

/// The meaning of the name of an error of the bus.
pub fn failure_named(name: &str) -> Failure {
    if let Some(word) = name.strip_prefix(ERROR_PREFIX) {
        return match word {
            "Refused" => Failure::Refused,
            "Changed" => Failure::Changed,
            "Missing" => Failure::Missing,
            "Limit" => Failure::Limit,
            "NoSpace" => Failure::NoSpace,
            "Busy" => Failure::Busy,
            "Failed" => Failure::Failed,
            _ => Failure::Unavailable,
        };
    }
    match name {
        "org.freedesktop.DBus.Error.AccessDenied"
        | "org.freedesktop.DBus.Error.AuthFailed"
        | "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired" => Failure::Denied,
        "org.freedesktop.DBus.Error.NoReply" | "org.freedesktop.DBus.Error.Timeout" => {
            Failure::TimedOut
        }
        "org.freedesktop.DBus.Error.Failed" => Failure::Failed,
        _ => Failure::Unavailable,
    }
}

/// The errors that the bus itself knows come as variants, not as names.
pub fn failure_fdo(error: &zbus::fdo::Error) -> Failure {
    use zbus::fdo::Error;
    match error {
        Error::AccessDenied(_)
        | Error::AuthFailed(_)
        | Error::InteractiveAuthorizationRequired(_) => Failure::Denied,
        Error::NoReply(_) | Error::Timeout(_) | Error::TimedOut(_) => Failure::TimedOut,
        Error::Failed(_) | Error::InvalidArgs(_) => Failure::Failed,
        _ => Failure::Unavailable,
    }
}

#[cfg(test)]
mod tests;
