//! The `org.sysdeck.Backups1` D-Bus object: four methods that are noted in the journal, and each
//! asks polkit before it does anything the caller could not do by themselves; and `Summary`, which
//! asks nobody and is not noted, because it says numbers and no name (`summary`) and is asked every
//! minute by each session.

use std::time::{Duration, Instant};
use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require, require_for};
use sysdeck_backup_snap::{LvmName, Source};
use sysdeck_backup_wire::{Beginning, CycleRequest, Refusal};

use sysdeck_core::backups::summary::{Summary, Wire};
use sysdeck_core::backups::{ACTION_BACKUPS_READ, ACTION_BACKUPS_RUN};
use tokio::sync::Mutex;
use zbus::{Connection, fdo, interface, message::Header};

use crate::runs::Runs;

/// How long a summary is kept: whoever may call it may call it as often as they like, and what it
/// costs (the records of every source) is paid once in this time and not once for each caller.
const SUMMARY_KEPT: Duration = Duration::from_secs(5);

pub struct BackupsService<R, A, J> {
    runs: R,
    authorizer: A,
    journal: J,
    summary: Mutex<Option<(Instant, Summary)>>,
    summary_kept: Duration,
}

impl<R, A, J> BackupsService<R, A, J> {
    pub fn new(runs: R, authorizer: A, journal: J) -> Self {
        Self {
            runs,
            authorizer,
            journal,
            summary: Mutex::new(None),
            summary_kept: SUMMARY_KEPT,
        }
    }

    /// How long a summary is kept (the tests do not wait five seconds, or want it kept for long).
    #[must_use]
    pub fn with_summary_kept(mut self, kept: Duration) -> Self {
        self.summary_kept = kept;
        self
    }
}

/// `vg/lv`, and nothing else: it is what a name is before it is anything.
fn volume(text: &str) -> Result<(LvmName, LvmName), fdo::Error> {
    let bad = || fdo::Error::InvalidArgs("a volume is written vg/lv".to_owned());
    let (vg, lv) = text.split_once('/').ok_or_else(bad)?;
    Ok((
        LvmName::new(vg).map_err(|_| bad())?,
        LvmName::new(lv).map_err(|_| bad())?,
    ))
}

/// `vg/lv`, `zfs:pool/dataset` or `btrfs:<uuid>/<subvolume>`: the one reading of a source that every part of the backups has.
fn source(text: &str) -> Result<Source, fdo::Error> {
    Source::parse(text).map_err(|_| {
        fdo::Error::InvalidArgs(
            "a source is written vg/lv, zfs:pool/dataset or btrfs:<uuid>/<subvolume>".to_owned(),
        )
    })
}

#[interface(name = "org.sysdeck.Backups1")]
impl<R, A, J> BackupsService<R, A, J>
where
    R: Runs + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// The volumes that may be backed up (`volume vg/lv`), how each stands in the calendar
    /// (`calendar vg/lv state=...`, see `calendar.rs`) and the runs that left a journal
    /// (`run <id> alive|left|unknown`).
    async fn status(
        &self,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<Vec<String>> {
        let result = self.read(interactive, &header).await;
        self.note(connection, &header, "backups status", &result)
            .await;
        result
    }

    /// Asks a run to begin on `volume` (`vg/lv`). Answers `started <run id>`; the run goes on by
    /// itself, and what comes of it is in the journal of the system.
    async fn run_now(
        &self,
        volume_name: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<String> {
        let what = format!("backups run {volume_name}");
        let result = match volume(&volume_name) {
            Ok((vg, lv)) => self.run(Source::lvm(&vg, &lv), interactive, &header).await,
            Err(error) => Err(error),
        };
        self.note(connection, &header, &what, &result).await;
        result
    }

    /// The same for any source: `vg/lv`, `zfs:pool/dataset` or `btrfs:<uuid>/<subvolume>`. `RunNow` stays for the volumes while
    /// the clients move; both go through the same checks, the same polkit action and the same
    /// note in the journal.
    async fn run_source_now(
        &self,
        source_name: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<String> {
        let what = format!("backups run {source_name}");
        let result = match source(&source_name) {
            Ok(chosen) => self.run(chosen, interactive, &header).await,
            Err(error) => Err(error),
        };
        self.note(connection, &header, &what, &result).await;
        result
    }

    /// How the backups stand as a whole, as `sysdeck_core::backups::summary::Wire`: a state of a closed
    /// list, whether a run is going, how long ago the oldest last good copy was, and counts of
    /// sources, late, failing, away and never copied. **No polkit and no note in the journal**: it
    /// says no name, no path and no text, and a session asks it every minute; what a person may not
    /// know is not in it.
    async fn summary(&self) -> Wire {
        self.summarized().await.to_wire()
    }

    /// Takes what a run that was killed left. Answers the counts of what it did.
    async fn sweep(
        &self,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<String> {
        let result = self.cleaning(interactive, &header).await;
        self.note(connection, &header, "backups sweep", &result)
            .await;
        result
    }
}

impl<R: Runs, A: Authorizer, J: Journal> BackupsService<R, A, J> {
    async fn note<T>(
        &self,
        connection: &Connection,
        header: &Header<'_>,
        what: &str,
        result: &fdo::Result<T>,
    ) {
        let outcome = result.as_ref().map(|_| ()).map_err(Clone::clone);
        note_request(&self.journal, connection, header, what, 0, &outcome).await;
    }

    /// The summary of a moment ago if there is one, else a new one. The lock is held while it is made,
    /// so callers that come together share one reading.
    async fn summarized(&self) -> Summary {
        let mut kept = self.summary.lock().await;
        if let Some((at, summary)) = *kept
            && at.elapsed() < self.summary_kept
        {
            return summary;
        }
        let summary = self.runs.summary().await;
        *kept = Some((Instant::now(), summary));
        summary
    }

    async fn read(&self, interactive: bool, header: &Header<'_>) -> fdo::Result<Vec<String>> {
        require(&self.authorizer, header, ACTION_BACKUPS_READ, interactive).await?;
        let volumes = self
            .runs
            .volumes()
            .await
            .map_err(|_| fdo::Error::Failed("the list of volumes cannot be read".into()))?;
        let mut lines: Vec<String> = volumes.into_iter().map(|v| format!("volume {v}")).collect();
        lines.extend(self.runs.calendar().await);
        lines.extend(self.runs.runs().await);
        Ok(lines)
    }

    /// What cannot be a volume is refused before polkit; then polkit; then the list of root's (so
    /// that someone who may not ask learns nothing of it); then the run.
    async fn run(
        &self,
        chosen: Source,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<String> {
        let about = Details::none().with("run", format_args!("a copy of {chosen}"));
        require_for(
            &self.authorizer,
            header,
            ACTION_BACKUPS_RUN,
            &about,
            interactive,
        )
        .await?;
        let listed = self
            .runs
            .volumes()
            .await
            .map_err(|_| fdo::Error::Failed("the list of volumes cannot be read".into()))?;
        if !listed.iter().any(|v| *v == chosen.to_string()) {
            return Err(fdo::Error::Failed(
                "that volume is not on the list of volumes to back up".into(),
            ));
        }
        let began = self.runs.start(&CycleRequest { source: chosen }).await;
        match began {
            Ok(Beginning::Began(run)) => Ok(format!("started {run}")),
            Ok(Beginning::Not(Refusal::Refused)) => {
                Err(fdo::Error::Failed("the run refused it".into()))
            }
            Ok(Beginning::Not(Refusal::Busy)) => Err(fdo::Error::Failed("the run is busy".into())),
            Ok(Beginning::Not(Refusal::Failed)) | Err(_) => {
                Err(fdo::Error::Failed("the run did not begin".into()))
            }
        }
    }

    async fn cleaning(&self, interactive: bool, header: &Header<'_>) -> fdo::Result<String> {
        let about = Details::none().with("run", "a sweep of what earlier runs left");
        require_for(
            &self.authorizer,
            header,
            ACTION_BACKUPS_RUN,
            &about,
            interactive,
        )
        .await?;
        self.runs
            .sweep()
            .await
            .map_err(|_| fdo::Error::Failed("the sweep could not be made".into()))
    }
}
