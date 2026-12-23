//! The driver's side: `ZfsRunner` over the sockets of the two classes of ZFS. A call is one connection,
//! one line out, one reply back, read with a cap and a total time, decoded as strictly as a request and
//! checked against what was asked: a class that answers with another snapshot than the one it was asked
//! to make, or a listing of another dataset, is an error and not an answer.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use sysdeck_backup_snap::{RunnerError, SnapshotName, ZfsName};
use sysdeck_backup_zfs::{Inspection, SnapRef, ZfsRunner};

use super::{
    reply::{self, MAX_ZFS_REPLY},
    request::ZfsRequest,
};
use crate::{
    client::{io_error, read_reply},
    duplex::{Connect, Duplex},
    error::WireError,
    reply::Outcome,
};

pub struct SocketZfs<C> {
    connect: C,
    wait: Duration,
    /// The wait of the call that makes the snapshot, if it is not `wait`.
    create_wait: Option<Duration>,
}

impl<C: Connect> SocketZfs<C> {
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
    fn wait_for(&self, request: &ZfsRequest) -> Duration {
        match request {
            ZfsRequest::Create { .. } => self.create_wait.unwrap_or(self.wait),
            _ => self.wait,
        }
    }

    fn call<T>(
        &mut self,
        request: &ZfsRequest,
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
        let text = read_reply(&mut stream, wait, MAX_ZFS_REPLY)?;
        decode(&text).map_err(|_| RunnerError::Failed)?
    }
}

impl<C: Connect> ZfsRunner for SocketZfs<C> {
    fn inspect(&mut self, dataset: &ZfsName) -> Result<Inspection, RunnerError> {
        self.call(
            &ZfsRequest::Inspect(dataset.clone()),
            reply::decode_inspection,
        )
    }

    fn create(&mut self, dataset: &ZfsName, name: &SnapshotName) -> Result<SnapRef, RunnerError> {
        let request = ZfsRequest::Create {
            dataset: dataset.clone(),
            name: name.clone(),
        };
        let made = self.call(&request, reply::decode_snapshot)?;
        if made.snapshot.dataset() == dataset && made.snapshot.name() == name {
            Ok(made)
        } else {
            Err(RunnerError::Failed)
        }
    }

    fn hold(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.call(&ZfsRequest::Hold(snap.clone()), crate::reply::decode_unit)
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path) -> Result<(), RunnerError> {
        let request = ZfsRequest::Mount {
            snap: snap.clone(),
            at: at.to_path_buf(),
        };
        self.call(&request, crate::reply::decode_unit)
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.call(
            &ZfsRequest::Unmount(at.to_path_buf()),
            crate::reply::decode_unit,
        )
    }

    fn release(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.call(
            &ZfsRequest::Release(snap.clone()),
            crate::reply::decode_unit,
        )
    }

    fn destroy(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.call(
            &ZfsRequest::Destroy(snap.clone()),
            crate::reply::decode_unit,
        )
    }

    fn ours(&mut self, dataset: &ZfsName) -> Result<Vec<SnapRef>, RunnerError> {
        let found = self.call(&ZfsRequest::Ours(dataset.clone()), reply::decode_ours)?;
        if found.len() > reply::MAX_OURS || found.iter().any(|s| s.snapshot.dataset() != dataset) {
            return Err(RunnerError::Failed);
        }
        Ok(found)
    }
}
