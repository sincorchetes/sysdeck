//! What the service asks of the machine: the volumes that may be backed up, to begin a run, to
//! sweep and how the runs stand. A trait, so that the service is tested without one.

use std::future::Future;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sysdeck_backup_cycle::Paths;
use sysdeck_backup_state::{MAINTAINED_FILE, PROFILE_FILE, REPOSITORY_PIN_FILE};
use sysdeck_backup_wire::{Beginning, CycleRequest, MAX_LINE};
use sysdeck_core::backups::summary::Summary;

use crate::summary::MaintenanceFiles;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    runtime::Handle,
    time::timeout,
};

/// The run is asked to begin and has this long to say so. A run that waits for a place (the
/// socket takes a few at a time) says nothing until it has one.
const BEGIN_WAIT: Duration = Duration::from_secs(20);

/// Nothing came back: the socket is not there, or what answered was not a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreachable;

pub trait Runs {
    /// The sources of the list of root's, as `vg/lv`, `zfs:pool/dataset` or `btrfs:<uuid>/<subvolume>`.
    fn volumes(&self) -> impl Future<Output = Result<Vec<String>, Unreachable>> + Send;
    fn start(
        &self,
        request: &CycleRequest,
    ) -> impl Future<Output = Result<Beginning, Unreachable>> + Send;
    /// What a sweep did, in one line of counts.
    fn sweep(&self) -> impl Future<Output = Result<String, Unreachable>> + Send;
    /// How each volume of the list stands (`calendar vg/lv state=...`, see `calendar`).
    fn calendar(&self) -> impl Future<Output = Vec<String>> + Send;
    /// How the backups stand as a whole: numbers and nothing else (`summary`).
    fn summary(&self) -> impl Future<Output = Summary> + Send;
    /// `run <id> alive|left|unknown`, for each journal there is.
    fn runs(&self) -> impl Future<Output = Vec<String>> + Send;
}

/// zbus calls the service on its own executor, which has no Tokio reactor or clock, so the work
/// is done on the runtime the service was made in.
pub struct Local {
    paths: Paths,
    runtime: Handle,
    begin_wait: Duration,
    profile: PathBuf,
    /// What the last round of maintenance left, a line of the unit of that round.
    maintained: PathBuf,
    /// The pin of the repository: the time of this file is the start of a maintenance that never ran.
    pinned: PathBuf,
}

impl Local {
    /// Must be called inside a Tokio runtime.
    pub fn new(paths: Paths) -> Self {
        Self {
            paths,
            runtime: Handle::current(),
            begin_wait: BEGIN_WAIT,
            profile: PROFILE_FILE.into(),
            maintained: MAINTAINED_FILE.into(),
            pinned: REPOSITORY_PIN_FILE.into(),
        }
    }

    /// Where the pin of the repository is (the tests keep their own).
    pub fn with_pinned(mut self, pinned: impl Into<PathBuf>) -> Self {
        self.pinned = pinned.into();
        self
    }

    /// Where the round of maintenance leaves its word (the tests keep their own).
    pub fn with_maintained(mut self, maintained: impl Into<PathBuf>) -> Self {
        self.maintained = maintained.into();
        self
    }

    /// Where the profile of the calendar is (the tests keep their own).
    pub fn with_profile(mut self, profile: impl Into<PathBuf>) -> Self {
        self.profile = profile.into();
        self
    }

    /// How long a run has to say it began (the tests do not wait twenty seconds).
    pub fn with_wait(mut self, wait: Duration) -> Self {
        self.begin_wait = wait;
        self
    }

    pub fn system() -> Self {
        Self::new(Paths::system())
    }

    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(Paths) -> T + Send + 'static,
    ) -> Result<T, Unreachable> {
        let paths = self.paths.clone();
        self.runtime
            .spawn_blocking(move || work(paths))
            .await
            .map_err(|_| Unreachable)
    }
}

/// The first line of the run, and no more: the connection is the run's, and it is let go.
async fn begin(socket: PathBuf, request: CycleRequest) -> Result<Beginning, Unreachable> {
    let mut stream = UnixStream::connect(&socket)
        .await
        .map_err(|_| Unreachable)?;
    stream
        .write_all(request.encode().as_bytes())
        .await
        .map_err(|_| Unreachable)?;
    let mut line = Vec::new();
    BufReader::new((&mut stream).take(MAX_LINE as u64 + 2))
        .read_until(b'\n', &mut line)
        .await
        .map_err(|_| Unreachable)?;
    let text = String::from_utf8(line).map_err(|_| Unreachable)?;
    let text = text.strip_suffix('\n').ok_or(Unreachable)?;
    Beginning::decode(text).map_err(|_| Unreachable)
}

impl Runs for Local {
    async fn volumes(&self) -> Result<Vec<String>, Unreachable> {
        self.blocking(|paths| {
            sysdeck_backup_lvm::load_volumes(&paths.volumes)
                .map(|list| list.sources().map(ToString::to_string).collect())
        })
        .await?
        .map_err(|_| Unreachable)
    }

    async fn start(&self, request: &CycleRequest) -> Result<Beginning, Unreachable> {
        let socket = self.paths.cycle_socket.clone();
        let wait = self.begin_wait;
        let request = request.clone();
        // The timer is made inside the task, on the runtime: here, on the executor of zbus, there is
        // no clock to make one with.
        let task = self
            .runtime
            .spawn(async move { timeout(wait, begin(socket, request)).await });
        task.await
            .map_err(|_| Unreachable)?
            .map_err(|_| Unreachable)?
    }

    async fn sweep(&self) -> Result<String, Unreachable> {
        self.blocking(|paths| {
            let volumes = sysdeck_backup_cycle::sweep(&paths)
                .map(|r| sysdeck_backup_cycle::summary(&r))
                .map_err(|_| Unreachable)?;
            // The datasets and the subvolumes are swept too, and a machine with none says nothing
            // more of them.
            let mut said = volumes;
            if let Some(report) =
                sysdeck_backup_cycle::sweep_zfs(&paths).map_err(|_| Unreachable)?
            {
                said = format!("{said} {}", sysdeck_backup_cycle::zfs_summary(&report));
            }
            match sysdeck_backup_cycle::sweep_btrfs(&paths, sysdeck_backup_cycle::fresh_run)
                .map_err(|_| Unreachable)?
            {
                Some(report) => Ok(format!(
                    "{said} {}",
                    sysdeck_backup_cycle::btrfs_summary(&report)
                )),
                None => Ok(said),
            }
        })
        .await?
    }

    async fn calendar(&self) -> Vec<String> {
        let (profile, maintained, pinned) = (
            self.profile.clone(),
            self.maintained.clone(),
            self.pinned.clone(),
        );
        self.blocking(move |paths| {
            let now = unix_now();
            match sysdeck_backup_lvm::load_volumes(&paths.volumes) {
                Ok(volumes) => {
                    let mut lines = crate::calendar::lines(&volumes, &paths.history, &profile, now);
                    // After the sources, one line for the maintenance of the repository.
                    lines.push(crate::calendar::maintenance_line(
                        &MaintenanceFiles {
                            left: &maintained,
                            pinned: &pinned,
                        },
                        now,
                    ));
                    lines
                }
                Err(_) => Vec::new(),
            }
        })
        .await
        .unwrap_or_default()
    }

    async fn summary(&self) -> Summary {
        let (profile, maintained, pinned) = (
            self.profile.clone(),
            self.maintained.clone(),
            self.pinned.clone(),
        );
        self.blocking(move |paths| {
            let running = sysdeck_backup_cycle::status(&paths)
                .iter()
                .any(|run| run.ends_with(" alive"));
            match sysdeck_backup_lvm::load_volumes(&paths.volumes) {
                Ok(volumes) => crate::summary::summarize(
                    &volumes,
                    &paths.history,
                    &profile,
                    &MaintenanceFiles {
                        left: &maintained,
                        pinned: &pinned,
                    },
                    unix_now(),
                    running,
                ),
                Err(_) => crate::summary::unreadable(running),
            }
        })
        .await
        .unwrap_or_else(|_| crate::summary::unreadable(false))
    }

    async fn runs(&self) -> Vec<String> {
        self.blocking(|paths| sysdeck_backup_cycle::status(&paths))
            .await
            .unwrap_or_default()
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
