//! One run on a subvolume: mount the top level, check and pin, snapshot (read-only, in our folder),
//! check again that nothing came to be inside, mount the snapshot read-only, copy, check that it is
//! still there, and then the cleanup, which is **unconditional**: whatever failed, each step that was
//! reached is given back (the mount of the snapshot, the snapshot, the top level, in that order), and
//! what cannot be is reported and left for the sweep, never hidden.

use std::path::PathBuf;

use sysdeck_backup_snap::{
    Capture, Copied, FsUuid, RunId, RunnerError, SnapshotName, SubvolumePath,
};

use crate::{
    SnapRef, SubvolUuid,
    report::{Cause, Leftover, Refusal, Report, Resource},
    runner::{BtrfsRunner, Inspection},
};

/// 256 MiB (268,435,456 bytes) of room, and 32 MiB (33,554,432 bytes) of metadata: with less a
/// snapshot is not made.
const MIN_FREE: u64 = 268_435_456;
const MIN_METADATA: u64 = 33_554_432;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The least that the file system may have free to write.
    pub min_free: u64,
    /// The least room of metadata that it may have, when it cannot make another chunk of it.
    pub min_metadata: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            min_free: MIN_FREE,
            min_metadata: MIN_METADATA,
        }
    }
}

pub struct Config {
    /// `/run/sysdeck-backup-mnt`: each run mounts its snapshot in `<run_dir>/<run id>` and the top
    /// level in `<run_dir>/<run id>-top`.
    pub run_dir: PathBuf,
    pub limits: Limits,
}

impl Config {
    pub fn top_of(&self, run: RunId) -> PathBuf {
        self.run_dir.join(format!("{run}-top"))
    }
}

pub struct Request {
    pub fs: FsUuid,
    pub subvolume: SubvolumePath,
    /// The UUID that the subvolume had when the profile was applied.
    pub pin: SubvolUuid,
    pub run: RunId,
    /// Unix seconds, given by the caller so that a test owns the clock.
    pub now: u64,
}

/// What the run holds right now, in the order it will give it back.
#[derive(Default)]
struct Held {
    top: Option<PathBuf>,
    snap: Option<SnapRef>,
    mount: Option<PathBuf>,
}

pub struct Cycle<'a, R, C> {
    pub config: &'a Config,
    pub runner: &'a mut R,
    pub capture: &'a mut C,
}

impl<R: BtrfsRunner, C: Capture> Cycle<'_, R, C> {
    pub fn run(&mut self, request: &Request) -> Report {
        let mut held = Held::default();
        let outcome = self.forward(request, &mut held);
        let left = self.cleanup(&held);
        Report { outcome, left }
    }

    fn forward(&mut self, req: &Request, held: &mut Held) -> Result<Copied, Cause> {
        let top = self.config.top_of(req.run);
        held.top = Some(top.clone());
        self.runner
            .mount_top(&req.fs, &top)
            .map_err(|_| Cause::Top)?;
        let found = self.inspect(req, &top)?;
        self.admit(&found)?;
        let name = SnapshotName::new(req.now, req.run).map_err(|_| Cause::Internal)?;
        let found = self.inspect(req, &top)?;
        let snap = self
            .runner
            .create(&top, &req.fs, &req.subvolume, &found.pin(), &name)
            .map_err(|_| Cause::Create)?;
        held.snap = Some(snap.clone());
        // What came to be inside while the snapshot was made may or may not be in it: the run is
        // refused, and it is the snapshot that is given back.
        let after = self.inspect(req, &top)?;
        if after.nested > 0 || after.mounted_inside > 0 {
            return Err(Cause::NestedAppeared);
        }
        let at = self.config.run_dir.join(req.run.to_string());
        self.runner
            .mount_snapshot(&top, &snap, &at)
            .map_err(|_| Cause::Mount)?;
        held.mount = Some(at.clone());
        // The class that copies sees the folder of the mounts, and the top level is the whole file
        // system, every subvolume and the homes of all included (finding A-32 of the audit of
        // 2026-12-29): it is let go before the copy, and the copy is not made if it cannot be.
        // It is mounted again afterwards, to read the snapshot again and to give it back.
        self.runner.unmount(&top).map_err(|_| Cause::Top)?;
        let copied = self.capture.copy(&at, &mut || true);
        self.runner
            .mount_top(&req.fs, &top)
            .map_err(|_| Cause::Top)?;
        let copied = copied.map_err(Cause::Copy)?;
        self.still_there(&top, &snap)?;
        Ok(copied)
    }

    /// A live read of the subvolume, and that it is the one that was pinned.
    fn inspect(&mut self, req: &Request, top: &std::path::Path) -> Result<Inspection, Cause> {
        let found = match self.runner.inspect(top, &req.fs, &req.subvolume) {
            Ok(found) => found,
            Err(RunnerError::Gone) => return Err(Cause::Refused(Refusal::NotASubvolume)),
            Err(_) => return Err(Cause::Inspect),
        };
        if found.uuid == req.pin {
            Ok(found)
        } else {
            Err(Cause::Changed)
        }
    }

    fn admit(&self, found: &Inspection) -> Result<(), Cause> {
        let limits = self.config.limits;
        let refusal = if !found.writable {
            Refusal::ReadOnlyFilesystem
        } else if found.missing > 0 {
            Refusal::DeviceMissing
        } else if found.nested > 0 {
            Refusal::NestedSubvolumes
        } else if found.mounted_inside > 0 {
            Refusal::MountedInside
        } else if found.free < limits.min_free {
            Refusal::NoSpace
        } else if found.metadata_free < limits.min_metadata && found.unallocated < limits.min_free {
            Refusal::NoMetadataSpace
        } else {
            return Ok(());
        };
        Err(Cause::Refused(refusal))
    }

    /// Our snapshot is still what it was: there, with its identity.
    fn still_there(&mut self, top: &std::path::Path, snap: &SnapRef) -> Result<(), Cause> {
        let live = self
            .runner
            .ours(top, &snap.fs)
            .map_err(|_| Cause::Changed)?;
        if live.contains(snap) {
            Ok(())
        } else {
            Err(Cause::Changed)
        }
    }

    /// Each step that was reached is given back, in the order that works, whatever happened before.
    fn cleanup(&mut self, held: &Held) -> Vec<Leftover> {
        let mut left = Vec::new();
        let mut note = |resource, result: Result<(), RunnerError>| match result {
            Ok(()) | Err(RunnerError::Gone) => {}
            Err(why) => left.push(Leftover { resource, why }),
        };
        if let Some(at) = &held.mount {
            note(Resource::Mount, self.runner.unmount(at));
        }
        if let (Some(snap), Some(top)) = (&held.snap, &held.top) {
            note(Resource::Snapshot, self.runner.destroy(top, snap));
        }
        if let Some(top) = &held.top {
            note(Resource::Top, self.runner.unmount(top));
        }
        left
    }
}
