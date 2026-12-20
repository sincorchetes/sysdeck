//! A restore that is begun and then asked about (`docs/design/backups.md`, "Restore, the jobs"): the
//! same checks as any restore, then a task of its own that holds the place until the class is gone,
//! and a job in the table that the person who began it can look at and stop.
//!
//! - **The job is the run**: 16 lowercase hex digits, made by the service after polkit and the place.
//! - **Only whoever began it sees it or stops it**, told by the bus, and the others are told that
//!   there is no such restore. Polkit is asked when it is begun and not again: looking and stopping
//!   give nothing that begun did not.
//! - **It ends once.** What is written down at the end, and the place that is given back, belong to
//!   the one move to an end state (`Jobs::end`), and a stop that comes later does nothing.

use std::collections::HashMap;
use std::sync::Arc;

use sysdeck_audit::Journal;
use sysdeck_authz::Authorizer;
use zbus::{Connection, fdo, message::Header, names::BusName};

use crate::{
    jobs::{Jobs, State, Stopping},
    restore_error::{RestoreError, unavailable},
    restore_parts::counts_map,
    restore_service::RestoreService,
    restore_work::folder_of,
    restores::{Restores, Told},
};

/// What `RestoreStatus` says: state, files, bytes, counts, folder and failure.
pub type Status = (String, u64, u64, HashMap<String, u64>, String, String);

fn missing() -> RestoreError {
    RestoreError::Missing("there is no such restore".into())
}

/// A job is the id of a run: 16 lowercase hex digits and nothing else.
fn job_number(job: &str) -> Result<u64, RestoreError> {
    let hex = job.len() == 16
        && job
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    hex.then(|| u64::from_str_radix(job, 16).ok())
        .flatten()
        .ok_or_else(|| RestoreError::Refused("a restore is 16 lowercase hex digits".into()))
}

/// Ends the job as a failure if the task is cut short in a way that does not get to end it (a
/// panic): a job that nobody ends would be going for ever.
struct Unsettled(Jobs, u64);

impl Drop for Unsettled {
    fn drop(&mut self) {
        self.0.end(self.1, Err("failed"));
    }
}

/// What is written down when a restore ends; no name and no path.
fn ended_line(run: u64, uid: u32, snapshot: &str, state: &State) -> String {
    let how = match state {
        State::Done { counts, .. } => format!(
            "done, files {} bytes {}",
            counts.get("files").copied().unwrap_or(0),
            counts.get("bytes").copied().unwrap_or(0)
        ),
        State::Failed(word) => (*word).to_owned(),
        other => other.word().to_owned(),
    };
    format!("restore {run:016x} of uid {uid} on snapshot {snapshot} ended: {how}")
}

impl<S, A, J> RestoreService<S, A, J>
where
    S: Restores + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    pub(crate) async fn beginning(
        &self,
        snapshot: &str,
        path: String,
        id: String,
        interactive: bool,
        header: &Header<'_>,
        connection: &Connection,
    ) -> Result<String, RestoreError> {
        let (request, place, run) = self
            .admitted(snapshot, path, id, interactive, header, connection)
            .await?;
        let cancel = self.jobs.begin(run, request.uid);
        let (restores, jobs, journal) = (
            Arc::clone(&self.restores),
            self.jobs.clone(),
            Arc::clone(&self.journal),
        );
        self.runtime.spawn(async move {
            // The place is given back when this task ends, which is after the class is gone.
            let _place = place;
            let _unsettled = Unsettled(jobs.clone(), run);
            let told: Told = {
                let jobs = jobs.clone();
                Arc::new(move |so_far| jobs.progress(run, so_far))
            };
            let result = match restores.restore(&request, told, cancel).await {
                Ok(Ok(counts)) => Ok((counts_map(&counts), folder_of(&request))),
                Ok(Err(word)) => Err(RestoreError::from(word).word()),
                Err(_) => Err(unavailable().word()),
            };
            if let Some(state) = jobs.end(run, result) {
                journal.note(&ended_line(run, request.uid, &request.snapshot, &state));
            }
        });
        Ok(format!("{run:016x}"))
    }

    /// The run and the user of the caller, if the job is well written.
    async fn owner(
        &self,
        job: &str,
        header: &Header<'_>,
        connection: &Connection,
    ) -> Result<(u64, u32), RestoreError> {
        let run = job_number(job)?;
        let refused = || RestoreError::Refused("a restore is for a person".into());
        let sender = header.sender().ok_or_else(refused)?.clone();
        let bus = fdo::DBusProxy::new(connection)
            .await
            .map_err(|_| refused())?;
        let uid = bus
            .get_connection_unix_user(BusName::Unique(sender))
            .await
            .map_err(|_| refused())?;
        Ok((run, uid))
    }

    pub(crate) async fn status(
        &self,
        job: &str,
        header: &Header<'_>,
        connection: &Connection,
    ) -> Result<Status, RestoreError> {
        let (run, uid) = self.owner(job, header, connection).await?;
        let view = self.jobs.view(run, uid).ok_or_else(missing)?;
        let word = view.state.word().to_owned();
        let so_far = (view.progress.files, view.progress.bytes);
        Ok(match view.state {
            State::Done { counts, folder } => {
                let at = |key: &str| counts.get(key).copied().unwrap_or(0);
                (
                    word,
                    at("files"),
                    at("bytes"),
                    counts,
                    folder,
                    String::new(),
                )
            }
            State::Failed(why) => (
                word,
                so_far.0,
                so_far.1,
                HashMap::new(),
                String::new(),
                why.to_owned(),
            ),
            _ => (
                word,
                so_far.0,
                so_far.1,
                HashMap::new(),
                String::new(),
                String::new(),
            ),
        })
    }

    pub(crate) async fn stopping(
        &self,
        job: &str,
        header: &Header<'_>,
        connection: &Connection,
    ) -> Result<String, RestoreError> {
        let (run, uid) = self.owner(job, header, connection).await?;
        match self.jobs.stop(run, uid) {
            Stopping::Unknown => Err(missing()),
            Stopping::Started => Ok(State::Cancelling.word().to_owned()),
            Stopping::Already => self
                .jobs
                .view(run, uid)
                .map(|view| view.state.word().to_owned())
                .ok_or_else(missing),
        }
    }
}
