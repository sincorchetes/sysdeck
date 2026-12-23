//! The driver's side: `BtrfsRunner` over the sockets of the two classes of Btrfs. A call is one
//! connection, one line out, one reply back, read with a cap and a total time, decoded as strictly as a
//! request and checked against what was asked: a class that answers with another snapshot than the one
//! it was asked to make, a listing of another file system or a mount that is not under the folder that
//! was asked about, is an error and not an answer.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use sysdeck_backup_btrfs::{BtrfsRunner, Inspection, Mounted, Pin, SnapRef};
use sysdeck_backup_snap::{FsUuid, RunnerError, SnapshotName, SubvolumePath};

use super::{
    reply::{self, MAX_BTRFS_REPLY, MAX_MOUNTED, MAX_OURS},
    request::BtrfsRequest,
};
use crate::{
    client::{io_error, read_reply},
    duplex::{Connect, Duplex},
    error::WireError,
    reply::Outcome,
};

pub struct SocketBtrfs<C> {
    connect: C,
    wait: Duration,
    /// The wait of the call that makes the snapshot, if it is not `wait`.
    create_wait: Option<Duration>,
}

impl<C: Connect> SocketBtrfs<C> {
    /// `wait` is for the whole of one call.
    pub fn new(connect: C, wait: Duration) -> Self {
        Self {
            connect,
            wait,
            create_wait: None,
        }
    }

    /// The call that makes the snapshot waits `wait` and not what the others do: while guests are
    /// frozen the answer is of no use once the watchdog of the unit that froze them has thawed.
    #[must_use]
    pub fn with_create_wait(mut self, wait: Duration) -> Self {
        self.create_wait = Some(wait);
        self
    }

    /// What one call may last: the one that makes a snapshot may have its own.
    fn wait_for(&self, request: &BtrfsRequest) -> Duration {
        match request {
            BtrfsRequest::Create { .. } => self.create_wait.unwrap_or(self.wait),
            _ => self.wait,
        }
    }

    fn call<T>(
        &mut self,
        request: &BtrfsRequest,
        decode: fn(&str) -> Result<Outcome<T>, WireError>,
    ) -> Result<T, RunnerError> {
        let line = request.encode().map_err(|_| RunnerError::Failed)?;
        let mut stream = self
            .connect
            .open(request.class())
            .map_err(|e| io_error(&e))?;
        let wait = self.wait_for(request);
        stream.limit_time(wait).map_err(|e| io_error(&e))?;
        stream
            .write_all(line.as_bytes())
            .map_err(|e| io_error(&e))?;
        stream.finish_writing().map_err(|e| io_error(&e))?;
        let text = read_reply(&mut stream, wait, MAX_BTRFS_REPLY)?;
        decode(&text).map_err(|_| RunnerError::Failed)?
    }
}

impl<C: Connect> BtrfsRunner for SocketBtrfs<C> {
    fn mount_top(&mut self, fs: &FsUuid, at: &Path) -> Result<(), RunnerError> {
        let request = BtrfsRequest::MountTop {
            fs: fs.clone(),
            at: at.to_path_buf(),
        };
        self.call(&request, crate::reply::decode_unit)
    }

    fn inspect(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
    ) -> Result<Inspection, RunnerError> {
        let request = BtrfsRequest::Inspect {
            top: top.to_path_buf(),
            fs: fs.clone(),
            subvolume: subvolume.clone(),
        };
        self.call(&request, reply::decode_inspection)
    }

    fn create(
        &mut self,
        top: &Path,
        fs: &FsUuid,
        subvolume: &SubvolumePath,
        source: &Pin,
        name: &SnapshotName,
    ) -> Result<SnapRef, RunnerError> {
        let request = BtrfsRequest::Create {
            top: top.to_path_buf(),
            fs: fs.clone(),
            subvolume: subvolume.clone(),
            pin: source.clone(),
            name: name.clone(),
        };
        let made = self.call(&request, reply::decode_snapshot)?;
        if made.fs == *fs && made.name == *name && made.parent == source.uuid {
            Ok(made)
        } else {
            Err(RunnerError::Failed)
        }
    }

    fn mount_snapshot(&mut self, top: &Path, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        let request = BtrfsRequest::MountSnapshot {
            top: top.to_path_buf(),
            snap: snap.clone(),
            at: at.to_path_buf(),
        };
        self.call(&request, crate::reply::decode_unit)
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.call(
            &BtrfsRequest::Unmount(at.to_path_buf()),
            crate::reply::decode_unit,
        )
    }

    fn destroy(&mut self, top: &Path, snap: &SnapRef) -> Result<(), RunnerError> {
        let request = BtrfsRequest::Destroy {
            top: top.to_path_buf(),
            snap: snap.clone(),
        };
        self.call(&request, crate::reply::decode_unit)
    }

    fn ours(&mut self, top: &Path, fs: &FsUuid) -> Result<Vec<SnapRef>, RunnerError> {
        let request = BtrfsRequest::Ours {
            top: top.to_path_buf(),
            fs: fs.clone(),
        };
        let found = self.call(&request, reply::decode_ours)?;
        if found.len() > MAX_OURS || found.iter().any(|s| s.fs != *fs) {
            return Err(RunnerError::Failed);
        }
        Ok(found)
    }

    fn mounted(&mut self, run_dir: &Path) -> Result<Vec<Mounted>, RunnerError> {
        let found = self.call(
            &BtrfsRequest::Mounted(run_dir.to_path_buf()),
            reply::decode_mounted,
        )?;
        if found.len() > MAX_MOUNTED || found.iter().any(|m| m.at.parent() != Some(run_dir)) {
            return Err(RunnerError::Failed);
        }
        Ok(found)
    }
}
