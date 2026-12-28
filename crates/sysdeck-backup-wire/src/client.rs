//! The driver's side: `SnapshotRunner` and `Inventory` over the sockets of the classes. A call is
//! one connection, one line out, one reply back. The reply is read with a cap and a total time, is
//! decoded as strictly as a request, and is checked against what was asked: a class that answers
//! with another volume than the one named is an error, not an answer.

use std::io::{ErrorKind, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use sysdeck_backup_snap::{
    FsKind, Inspection, Inventory, LvRef, LvmName, Plan, RunnerError, Seen, SnapRef,
    SnapshotRunner, Usage, mount_options,
};

use crate::{
    duplex::{Connect, Duplex},
    error::WireError,
    reply::{self, MAX_REPLY, Outcome},
    request::Request,
    server::Class,
};

pub struct SocketRunner<C> {
    connect: C,
    wait: Duration,
    /// The wait of the call that makes the snapshot, if it is not `wait`.
    create_wait: Option<Duration>,
}

pub(crate) fn io_error(error: &std::io::Error) -> RunnerError {
    match error.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => RunnerError::TimedOut,
        _ => RunnerError::Failed,
    }
}

/// All of the reply, up to the cap, before the deadline.
pub(crate) fn read_reply(
    stream: &mut impl Duplex,
    wait: Duration,
    most: usize,
) -> Result<String, RunnerError> {
    let (started, mut bytes, mut chunk) = (Instant::now(), Vec::new(), [0u8; 8192]);
    loop {
        if started.elapsed() >= wait {
            return Err(RunnerError::TimedOut);
        }
        match stream.read(&mut chunk) {
            Ok(0) => break,
            // A read that says more than it was given room for is not a reply.
            Ok(read) => bytes.extend_from_slice(chunk.get(..read).ok_or(RunnerError::Failed)?),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(io_error(&error)),
        }
        if bytes.len() > most {
            return Err(RunnerError::Failed);
        }
    }
    String::from_utf8(bytes).map_err(|_| RunnerError::Failed)
}

impl<C: Connect> SocketRunner<C> {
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
    fn wait_for(&self, request: &Request) -> Duration {
        match request {
            Request::Create(_) => self.create_wait.unwrap_or(self.wait),
            _ => self.wait,
        }
    }

    fn call<T>(
        &mut self,
        request: &Request,
        decode: fn(&str) -> Result<Outcome<T>, WireError>,
    ) -> Result<T, RunnerError> {
        let line = request.encode().map_err(|_| RunnerError::Failed)?;
        let mut stream = self
            .connect
            .open(Class::of(request))
            .map_err(|e| io_error(&e))?;
        let wait = self.wait_for(request);
        stream.limit_time(wait).map_err(|e| io_error(&e))?;
        stream
            .write_all(line.as_bytes())
            .map_err(|e| io_error(&e))?;
        stream.finish_writing().map_err(|e| io_error(&e))?;
        let text = read_reply(&mut stream, wait, MAX_REPLY)?;
        decode(&text).map_err(|_| RunnerError::Failed)?
    }
}

impl<C: Connect> SnapshotRunner for SocketRunner<C> {
    fn inspect(&mut self, origin: &LvRef) -> Result<Inspection, RunnerError> {
        self.call(&Request::Inspect(origin.clone()), reply::decode_inspection)
    }

    fn create(&mut self, plan: &Plan) -> Result<SnapRef, RunnerError> {
        let made = self.call(&Request::Create(plan.clone()), reply::decode_snap)?;
        if made.vg == plan.origin.vg && made.name == plan.name {
            Ok(made)
        } else {
            Err(RunnerError::Failed)
        }
    }

    fn activate(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.call(&Request::Activate(snap.clone()), reply::decode_unit)
    }

    fn mount(&mut self, snap: &SnapRef, at: &Path, options: &str) -> Result<(), RunnerError> {
        let fs = [FsKind::Ext4, FsKind::Xfs]
            .into_iter()
            .find(|fs| mount_options(*fs) == options)
            .ok_or(RunnerError::Failed)?;
        let request = Request::Mount {
            snap: snap.clone(),
            fs,
            at: at.to_path_buf(),
        };
        self.call(&request, reply::decode_unit)
    }

    fn usage(&mut self, snap: &SnapRef) -> Result<Usage, RunnerError> {
        self.call(&Request::Usage(snap.clone()), reply::decode_usage)
    }

    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.call(&Request::Unmount(at.to_path_buf()), reply::decode_unit)
    }

    fn remove(&mut self, snap: &SnapRef) -> Result<(), RunnerError> {
        self.call(&Request::Remove(snap.clone()), reply::decode_unit)
    }
}

impl<C: Connect> Inventory for SocketRunner<C> {
    fn list(&mut self) -> Result<Vec<Seen>, RunnerError> {
        self.call(&Request::List, reply::decode_list)
    }

    fn find(&mut self, vg: &LvmName, lv: &LvmName) -> Result<Option<Seen>, RunnerError> {
        let request = Request::Find {
            vg: vg.clone(),
            lv: lv.clone(),
        };
        let found = self.call(&request, reply::decode_found)?;
        match found {
            Some(item) if item.vg != *vg || item.lv != *lv => Err(RunnerError::Failed),
            other => Ok(other),
        }
    }
}
