//! The run on a Btrfs subvolume, once the lock is held: read the subvolume to pin its UUID, say that
//! the run began, and go through the two classes of Btrfs. What it reads, makes and gives back is the
//! model of `sysdeck-backup-btrfs`; here there is only the order, and the sockets.

use std::time::Duration;

use sysdeck_backup_btrfs::{
    BtrfsRunner, Config, Cycle, Limits, Report, Request, SubvolUuid, Sweeper,
};
use sysdeck_backup_lvm::{FlockLiveness, RunLock, load_volumes};
use sysdeck_backup_snap::{Capture, FsUuid, RunId, RunnerError, Source, SubvolumePath};
use sysdeck_backup_wire::{Beginning, Refusal, SocketBtrfs, UnixConnect};

use crate::{Need, Paths, Quiesced, Ran, SocketFreezer, driver, quiesce};

/// One call to a class has this long, a delete with quotas included.
const CLASS_WAIT: Duration = Duration::from_secs(120);

/// A `BtrfsRunner` that is the two classes of Btrfs.
pub fn classes(paths: &Paths) -> SocketBtrfs<UnixConnect> {
    SocketBtrfs::new(
        UnixConnect::new(&paths.snapshot_socket, &paths.mount_socket)
            .with_btrfs(&paths.btrfs_snapshot_socket, &paths.btrfs_mount_socket),
        CLASS_WAIT,
    )
}

/// The classes of Btrfs, with the wait of the call that makes a snapshot that this run needs.
pub fn classes_for(paths: &Paths, need: Need) -> SocketBtrfs<UnixConnect> {
    let runner = classes(paths);
    match driver::create_wait(need) {
        Some(wait) => runner.with_create_wait(wait),
        None => runner,
    }
}

pub fn config(paths: &Paths) -> Config {
    Config {
        run_dir: paths.mount_root.clone(),
        limits: Limits::default(),
    }
}

/// The UUID of the subvolume as it is now: the run acts on this one and on no other that is made at
/// the same path later. A subvolume has to be seen through the top level of its file system, so the
/// top level is mounted for the reading and given back; the run mounts it again and checks, each
/// time it reads the subvolume, that it is still this one.
fn pin(
    runner: &mut impl BtrfsRunner,
    config: &Config,
    run: RunId,
    (fs, subvolume): (&FsUuid, &SubvolumePath),
) -> Result<SubvolUuid, Refusal> {
    let top = config.top_of(run);
    runner.mount_top(fs, &top).map_err(|_| Refusal::Failed)?;
    let seen = runner.inspect(&top, fs, subvolume);
    let given_back = runner.unmount(&top);
    let seen = match seen {
        Ok(seen) => seen,
        Err(RunnerError::Gone) => return Err(Refusal::Refused),
        Err(_) => return Err(Refusal::Failed),
    };
    given_back.map_err(|_| Refusal::Failed)?;
    Ok(seen.uuid)
}

pub fn run_btrfs(
    paths: &Paths,
    (fs, subvolume): (&FsUuid, &SubvolumePath),
    run: RunId,
    now: u64,
    say: &mut impl FnMut(String),
    capture: &mut impl Capture,
) -> Result<Ran, Refusal> {
    // The profile of guests first: one that cannot be read must not make the top level be mounted.
    let need = quiesce::need(&paths.guests);
    if need == Need::Unknown {
        return Err(Refusal::Failed);
    }
    let mut runner = classes_for(paths, need);
    let config = config(paths);
    let pinned = pin(&mut runner, &config, run, (fs, subvolume))?;
    say(Beginning::Began(run).encode());
    let request = Request {
        fs: fs.clone(),
        subvolume: subvolume.clone(),
        pin: pinned,
        run,
        now,
    };
    let report = if need == Need::Yes {
        let freezer = SocketFreezer::new(&paths.guest_socket);
        let source = Source::Btrfs {
            fs: fs.clone(),
            subvolume: subvolume.clone(),
        };
        let mut quiesced = Quiesced::new(runner, freezer, run, source);
        drive(&config, &mut quiesced, &request, capture)
    } else {
        drive(&config, &mut runner, &request, capture)
    };
    Ok(Ran::of_btrfs(&report))
}

/// One run of the layer on `runner`.
fn drive<R: BtrfsRunner>(
    config: &Config,
    runner: &mut R,
    request: &Request,
    capture: &mut impl Capture,
) -> Report {
    Cycle {
        config,
        runner,
        capture,
    }
    .run(request)
}

pub type SweepBtrfs = sysdeck_backup_btrfs::SweepReport;

/// What a run on a subvolume that was killed left, taken by the live system and by the file systems
/// that root listed. **A machine with no subvolume in the list asks nothing of the classes of
/// Btrfs**, so one that has no Btrfs is not told off for it. The sweep mounts each top level at the
/// place of a run of its own (`new_guard` gives the id, and is asked only if there is something to
/// sweep), whose lock it holds meanwhile, so that no other sweep takes that mount.
pub fn sweep_btrfs(
    paths: &Paths,
    new_guard: impl FnOnce() -> Option<RunId>,
) -> Result<Option<SweepBtrfs>, RunnerError> {
    let list = load_volumes(&paths.volumes)?;
    let mut filesystems: Vec<FsUuid> = Vec::new();
    for source in list.sources() {
        if let Source::Btrfs { fs, .. } = source
            && !filesystems.contains(fs)
        {
            filesystems.push(fs.clone());
        }
    }
    if filesystems.is_empty() {
        return Ok(None);
    }
    let guard = new_guard().ok_or(RunnerError::Failed)?;
    let lock = RunLock::take(&paths.state_dir, guard)?;
    let (mut runner, mut live) = (classes(paths), FlockLiveness::new(&paths.state_dir));
    let report = Sweeper {
        runner: &mut runner,
        liveness: &mut live,
        run_dir: paths.mount_root.clone(),
        guard,
    }
    .sweep(&filesystems);
    lock.release();
    Ok(Some(report))
}

/// Counts only, never a name from the system.
pub fn summary(report: &SweepBtrfs) -> String {
    format!(
        "btrfs removed={} unmounted={} kept={} unread={}",
        report.removed,
        report.unmounted,
        report.kept.len(),
        report.unread
    )
}
