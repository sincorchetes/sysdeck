//! Reading the machine, and asking logind for a choice first when there is one.

use std::path::Path;

use sysdeck_panel::Job;
use zbus::Connection;

use crate::{
    ID,
    bus::{self, Choice, Next},
    read::{self, Firmware},
};

#[derive(Debug, Default)]
pub struct Snapshot {
    pub firmware: Firmware,
    /// `None` when logind could not be asked.
    pub next: Option<Next>,
    /// Why a choice, or reading the next boot, did not work.
    pub failure: Option<String>,
    pub chosen: bool,
}

/// The reason logind or polkit gave, cut and without control characters.
fn reason(error: zbus::Error) -> String {
    error
        .to_string()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
}

async fn run(choice: Option<Choice>) -> Snapshot {
    let firmware = tokio::task::spawn_blocking(|| read::firmware(Path::new("/")))
        .await
        .unwrap_or_default();
    let mut snapshot = Snapshot {
        firmware,
        ..Snapshot::default()
    };
    let conn = match Connection::system().await {
        Ok(conn) => conn,
        Err(e) => {
            snapshot.failure = Some(reason(e));
            return snapshot;
        }
    };
    if let Some(choice) = choice {
        match bus::choose(&conn, &choice).await {
            Ok(()) => snapshot.chosen = true,
            Err(e) => snapshot.failure = Some(reason(e)),
        }
    }
    match bus::next(&conn).await {
        Ok(next) => snapshot.next = Some(next),
        Err(e) => {
            snapshot.failure.get_or_insert_with(|| reason(e));
        }
    }
    snapshot
}

pub fn job(choice: Option<Choice>) -> Job {
    Job::new(ID, |out| async move {
        out.send(run(choice).await).await;
    })
}
