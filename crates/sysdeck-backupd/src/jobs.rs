//! The restores that go and the ones that have just ended, in memory only (`docs/design/backups.md`,
//! "Restore, the jobs"). A job is begun, goes on in a task of its own, and ends **once**: the move to
//! an end state is made under the lock and says whether it was this call that made it, so that what
//! is written down at the end, and the place that is given back, happen once whoever comes later.
//!
//! Only the person who began a job can see it or stop it, and anybody else is told that there is no
//! such job. What is kept after the end is bounded (a few, and for a while), the oldest first, so
//! that a person who never asks again leaves nothing behind.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sysdeck_backup_wire::Progress;

use crate::restores::Cancel;

/// How many jobs that have ended are kept.
pub const KEPT_ENDED: usize = 8;
/// For how long a job that has ended is kept.
pub const KEPT_FOR: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Running,
    /// Told to stop: the class is being waited for, and the place is not free yet.
    Cancelling,
    Done {
        counts: HashMap<String, u64>,
        folder: String,
    },
    /// The word of the error (`RestoreError::word`).
    Failed(&'static str),
    Cancelled,
}

impl State {
    pub fn word(&self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Cancelling => "cancelling",
            Self::Done { .. } => "done",
            Self::Failed(_) => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    fn ended(&self) -> bool {
        !matches!(self, Self::Running | Self::Cancelling)
    }
}

struct Job {
    uid: u32,
    state: State,
    progress: Progress,
    cancel: Cancel,
    ended_at: Option<Instant>,
}

/// What a person sees of a job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub state: State,
    pub progress: Progress,
}

/// What asking to stop came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopping {
    /// There is no such job, or it is somebody else's.
    Unknown,
    /// This call is the one that told it to stop.
    Started,
    /// It was already stopping or had ended: nothing was done.
    Already,
}

#[derive(Clone)]
pub struct Jobs {
    table: Arc<Mutex<HashMap<u64, Job>>>,
    kept: usize,
    kept_for: Duration,
}

impl Default for Jobs {
    fn default() -> Self {
        Self::keeping(KEPT_ENDED, KEPT_FOR)
    }
}

impl Jobs {
    /// A table that keeps `kept` jobs that have ended, each for `kept_for` (the tests keep little).
    pub fn keeping(kept: usize, kept_for: Duration) -> Self {
        Self {
            table: Arc::default(),
            kept,
            kept_for,
        }
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Job>> {
        self.table
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Makes room, taking out what has been kept too long and then the oldest of what is over the number.
    fn sweep(&self, table: &mut HashMap<u64, Job>) {
        let now = Instant::now();
        table.retain(|_, job| {
            job.ended_at
                .is_none_or(|at| now.duration_since(at) < self.kept_for)
        });
        let mut ended: Vec<(u64, Instant)> = table
            .iter()
            .filter_map(|(run, job)| job.ended_at.map(|at| (*run, at)))
            .collect();
        ended.sort_by_key(|(_, at)| *at);
        let extra = ended.len().saturating_sub(self.kept);
        for (run, _) in ended.into_iter().take(extra) {
            table.remove(&run);
        }
    }

    /// A job that goes, for `uid`. The notice that stops it is what comes back.
    pub fn begin(&self, run: u64, uid: u32) -> Cancel {
        let mut table = self.locked();
        self.sweep(&mut table);
        let cancel = Cancel::default();
        table.insert(
            run,
            Job {
                uid,
                state: State::Running,
                progress: Progress::default(),
                cancel: Arc::clone(&cancel),
                ended_at: None,
            },
        );
        cancel
    }

    /// What the class says it has written; ignored once the job has ended.
    pub fn progress(&self, run: u64, so_far: Progress) {
        if let Some(job) = self.locked().get_mut(&run).filter(|job| !job.state.ended()) {
            job.progress = so_far;
        }
    }

    /// The job, if it is `uid`'s.
    pub fn view(&self, run: u64, uid: u32) -> Option<View> {
        let mut table = self.locked();
        self.sweep(&mut table);
        table
            .get(&run)
            .filter(|job| job.uid == uid)
            .map(|job| View {
                state: job.state.clone(),
                progress: job.progress,
            })
    }

    /// Tells the job to stop, if it is `uid`'s and it goes. Only the first call does anything.
    pub fn stop(&self, run: u64, uid: u32) -> Stopping {
        let mut table = self.locked();
        let Some(job) = table.get_mut(&run).filter(|job| job.uid == uid) else {
            return Stopping::Unknown;
        };
        if job.state != State::Running {
            return Stopping::Already;
        }
        job.state = State::Cancelling;
        job.cancel.notify_one();
        Stopping::Started
    }

    /// Ends the job with how it came out, **once**: `None` if it had already ended, which is also what
    /// a late call, or the guard of a task that did end it, gets. What is cut short (the class is
    /// gone) is `Cancelled` if it was told to stop, and a failure if it was not; a restore that was
    /// whole when it was told to stop is whole.
    pub fn end(
        &self,
        run: u64,
        result: Result<(HashMap<String, u64>, String), &'static str>,
    ) -> Option<State> {
        let mut table = self.locked();
        let job = table.get_mut(&run).filter(|job| !job.state.ended())?;
        job.state = match result {
            Ok((counts, folder)) => State::Done { counts, folder },
            Err("unavailable") if job.state == State::Cancelling => State::Cancelled,
            Err(word) => State::Failed(word),
        };
        job.ended_at = Some(Instant::now());
        Some(job.state.clone())
    }

    /// How many jobs there are, going or kept.
    pub fn len(&self) -> usize {
        self.locked().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
