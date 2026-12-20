//! What the panel asks of the backups, as a trait: the real one is the bus (`dbus`), and the tests
//! have a fake. Every call is made as the person, with the right to ask them for a password.
//!
//! A restore is **begun** and then **asked about**: no call lasts as long as a restore does.

use futures_util::future::BoxFuture;

use crate::model::{Entry, Failure, Listing, Pin, Snapshot, Status};

pub type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub trait BackupsClient: Send + Sync {
    fn snapshots(&self) -> Answer<'_, Listing<Snapshot>>;
    fn tree(&self, snapshot: &str, path: &str) -> Answer<'_, Listing<Entry>>;
    /// Begins the restore of what `pin` says and gives its job.
    fn start(&self, pin: &Pin) -> Answer<'_, String>;
    fn status(&self, job: &str) -> Answer<'_, Status>;
    /// Tells the job to stop; what comes of it is in its status.
    fn cancel(&self, job: &str) -> Answer<'_, ()>;
    /// The lines of `Status` of the service: the volumes, how each stands in the calendar and the runs
    /// that a crash left (`sysdeck_backupd::calendar`).
    fn report(&self) -> Answer<'_, Vec<String>>;
    /// Asks for a run of the source now: `vg/lv` or `zfs:pool/dataset`, as the status says it. Answers
    /// when the run has begun, not when it ends.
    fn run_now(&self, source: &str) -> Answer<'_, String>;
}
