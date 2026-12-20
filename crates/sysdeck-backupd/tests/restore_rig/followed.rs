//! A restore as the panel asks it: begun, and followed until it ends.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::time::Duration;

use super::{Rig, error_name};

pub type Status = (String, u64, u64, HashMap<String, u64>, String, String);

/// The job, or the name of the error that kept it from beginning.
pub async fn start(rig: &Rig, snapshot: &str, path: &str, id: &str) -> Result<String, String> {
    call!(rig, "StartRestore", (snapshot, path, id, false))
        .map(|reply| reply.body().deserialize::<String>().unwrap())
        .map_err(|error| error_name(Err(error)))
}

pub async fn status(rig: &Rig, job: &str) -> Result<Status, String> {
    call!(rig, "RestoreStatus", (job,))
        .map(|reply| reply.body().deserialize::<Status>().unwrap())
        .map_err(|error| error_name(Err(error)))
}

pub async fn cancel(rig: &Rig, job: &str) -> Result<String, String> {
    call!(rig, "CancelRestore", (job,))
        .map(|reply| reply.body().deserialize::<String>().unwrap())
        .map_err(|error| error_name(Err(error)))
}

/// Waits until the job says `state`.
pub async fn until(rig: &Rig, job: &str, state: &str) -> Status {
    for _ in 0..500 {
        let now = status(rig, job).await.unwrap();
        if now.0 == state {
            return now;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the job never said {state}");
}

/// The name that the error of a word of the class has.
fn name_of(word: &str) -> String {
    let name = match word {
        "refused" => "Refused",
        "changed" => "Changed",
        "missing" => "Missing",
        "limit" => "Limit",
        "nospace" => "NoSpace",
        "busy" => "Busy",
        "failed" => "Failed",
        _ => "Unavailable",
    };
    format!("org.sysdeck.Backups1.Error.{name}")
}

/// A restore from its beginning to its end: the counts and the folder, or the name of the error that
/// stopped it from beginning, or of the word that it ended with.
pub async fn restore(
    rig: &Rig,
    snapshot: &str,
    path: &str,
    id: &str,
) -> Result<(HashMap<String, u64>, String), String> {
    let job = start(rig, snapshot, path, id).await?;
    for _ in 0..1000 {
        let now = status(rig, &job).await?;
        match now.0.as_str() {
            "done" => return Ok((now.3, now.4)),
            "failed" => return Err(name_of(&now.5)),
            "cancelled" => return Err("cancelled".into()),
            _ => tokio::time::sleep(Duration::from_millis(10)).await,
        }
    }
    Err("never ended".into())
}
