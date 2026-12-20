//! `org.sysdeck.Backups1.Restore`: what the system backups hold, listed and put back for the person
//! who asks (`docs/design/backups.md`, "Restore"). Beside the interface of the runs, on the same
//! object, and a thin front like it: the work is the class's, and this decides who is asking, whether
//! they may, whether there is room for one more, and what is said of it.
//!
//! - **Who a restore is for is taken from the bus**, never from an argument: the user id of the caller
//!   and one of their groups, and only a person (`PEOPLE_UIDS`, `PEOPLE_GIDS`) is served, before polkit
//!   is asked and before the class is. The class checks it again.
//! - **Polkit is asked, then the room, then the run is made**, and only then is the class called: what
//!   is refused makes nothing and spends nothing.
//! - **Room:** one restore for each person at a time and two in all, `Busy` at once and never a queue; a
//!   place is given back by whatever way the call ends (it is a guard that is dropped).
//! - **What a request holds is checked as the class will read it** before it is sent: a snapshot or an
//!   id that is not 64 digits would otherwise be text on a socket.
//! - **What is said:** counts, or one word of the closed list as the name of the error
//!   (`org.sysdeck.Backups1.Error.*`), and `Unavailable` for a class that could not be reached
//!   whatever the cause, which is in the journal. No name from the repository is ever in an answer or
//!   in the journal.

use std::collections::HashMap;
use std::sync::Arc;

use sysdeck_audit::Journal;
use sysdeck_authz::Authorizer;
use tokio::runtime::Handle;
use zbus::{Connection, interface, message::Header};

use crate::restore_parts::{EntryRow, People, SnapshotRow, fresh_run};
use crate::{jobs::Jobs, places::Places, restore_error::RestoreError, restores::Restores};

pub struct RestoreService<S, A, J> {
    pub(crate) restores: Arc<S>,
    pub(crate) authorizer: A,
    pub(crate) journal: Arc<J>,
    pub(crate) people: People,
    pub(crate) places: Places,
    pub(crate) jobs: Jobs,
    pub(crate) run: fn() -> Option<u64>,
    /// The runtime where the restores go on: the methods of the bus run on the executor of zbus.
    pub(crate) runtime: Handle,
}

impl<S, A, J> RestoreService<S, A, J> {
    pub fn new(restores: S, authorizer: A, journal: J) -> Self {
        Self {
            restores: Arc::new(restores),
            authorizer,
            journal: Arc::new(journal),
            people: People::of_the_system(),
            places: Places::default(),
            jobs: Jobs::default(),
            run: fresh_run,
            runtime: Handle::current(),
        }
    }

    /// Who may be given a restore (the tests are run by a person of their own).
    #[must_use]
    pub fn with_people(mut self, people: People) -> Self {
        self.people = people;
        self
    }

    /// Where the id of a run comes from (a test wants to know it).
    #[must_use]
    pub fn with_run(mut self, run: fn() -> Option<u64>) -> Self {
        self.run = run;
        self
    }

    /// How many jobs that have ended are kept, and for how long (the tests keep little).
    #[must_use]
    pub fn with_jobs(mut self, jobs: Jobs) -> Self {
        self.jobs = jobs;
        self
    }
}

#[interface(name = "org.sysdeck.Backups1.Restore")]
impl<S, A, J> RestoreService<S, A, J>
where
    S: Restores + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// The newest snapshots, and whether there were more.
    async fn list_snapshots(
        &self,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(Vec<SnapshotRow>, bool), RestoreError> {
        let result = self.snapshots(interactive, &header).await;
        let outcome = result.as_ref().map(|_| ());
        self.note(connection, &header, "backups list snapshots", &outcome)
            .await;
        result
    }

    /// The entries of a folder of a snapshot: kind, size, what confirms a restore of it, and the name;
    /// whether there were more, and how many were left out because their name is not plain.
    async fn list_tree(
        &self,
        snapshot: String,
        path: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(Vec<EntryRow>, bool, u32), RestoreError> {
        let result = self.tree(snapshot, path, interactive, &header).await;
        let outcome = result.as_ref().map(|_| ());
        self.note(connection, &header, "backups list tree", &outcome)
            .await;
        result
    }

    /// Puts what `id` confirms, at `path` of `snapshot`, into a folder of the caller: the counts, and
    /// the folder (the one above it is not listable by the person).
    async fn restore(
        &self,
        snapshot: String,
        path: String,
        id: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(HashMap<String, u64>, String), RestoreError> {
        let result = self
            .restoring(&snapshot, path, id, interactive, &header, connection)
            .await;
        let what = match &result {
            Ok((counts, _)) => format!(
                "backups restore {snapshot} -> files {} bytes {}",
                counts["files"], counts["bytes"]
            ),
            Err(error) => format!("backups restore {snapshot} -> {}", error.word()),
        };
        let outcome = result.as_ref().map(|_| ());
        self.note(connection, &header, &what, &outcome).await;
        result
    }

    /// Begins a restore and gives back the job that follows it, once polkit has said yes and there is
    /// a place. The restore goes on whatever the caller does; it is asked about and stopped by the
    /// job.
    async fn start_restore(
        &self,
        snapshot: String,
        path: String,
        id: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<String, RestoreError> {
        let result = self
            .beginning(&snapshot, path, id, interactive, &header, connection)
            .await;
        let what = match &result {
            Ok(job) => format!("backups restore start {snapshot} -> job {job}"),
            Err(error) => format!("backups restore start {snapshot} -> {}", error.word()),
        };
        let outcome = result.as_ref().map(|_| ());
        self.note(connection, &header, &what, &outcome).await;
        result
    }

    /// How a job goes: its state (`running`, `cancelling`, `done`, `failed`, `cancelled`), the files and
    /// bytes written so far, the counts and the folder of a restore that is done, and the word of a
    /// failure. Only the person who began it sees it.
    async fn restore_status(
        &self,
        job: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(String, u64, u64, HashMap<String, u64>, String, String), RestoreError> {
        self.status(&job, &header, connection).await
    }

    /// Tells a job to stop. It does nothing, and says so, to one that is stopping or has ended.
    async fn cancel_restore(
        &self,
        job: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<String, RestoreError> {
        let result = self.stopping(&job, &header, connection).await;
        let what = match &result {
            Ok(state) => format!("backups restore cancel {job} -> {state}"),
            Err(error) => format!("backups restore cancel {job} -> {}", error.word()),
        };
        let outcome = result.as_ref().map(|_| ());
        self.note(connection, &header, &what, &outcome).await;
        result
    }
}
