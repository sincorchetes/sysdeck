//! The class's side: read one request until the end, check it, do it with the runner, write one
//! reply. A class serves only the verbs of its job; anything else, and anything that is not
//! exactly one well-formed line, gets `ERR failed` and the runner is not called.

use std::io::{self, Read, Write};

use sysdeck_backup_snap::{Inventory, SnapshotRunner, mount_options};

use crate::{error::WireError, fields::MAX_LINE, reply, request::Request};

/// The classes that hold `CAP_SYS_ADMIN`; each is its own unit. The two of ZFS and the two of Btrfs are apart from the two
/// of LVM: the units of ZFS have the device `/dev/zfs` and the units of LVM never do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Reads and makes and removes the snapshots.
    Snapshot,
    /// Mounts them and unmounts them.
    Mount,
    /// The snapshots of ZFS: reads, makes, holds and removes them.
    ZfsSnapshot,
    /// Mounts a snapshot of ZFS and unmounts it.
    ZfsMount,
    /// The snapshots of Btrfs: reads a subvolume, makes, lists and removes them.
    BtrfsSnapshot,
    /// Mounts the top level of a Btrfs and a snapshot, unmounts them and lists the mounts of runs.
    BtrfsMount,
}

impl Class {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "snapshot" => Some(Self::Snapshot),
            "mount" => Some(Self::Mount),
            "zfs-snapshot" => Some(Self::ZfsSnapshot),
            "zfs-mount" => Some(Self::ZfsMount),
            "btrfs-snapshot" => Some(Self::BtrfsSnapshot),
            "btrfs-mount" => Some(Self::BtrfsMount),
            _ => None,
        }
    }

    /// The class that serves a request: mounting is the `Mount` class's job and nothing else is.
    pub fn of(request: &Request) -> Self {
        match request {
            Request::Mount { .. } | Request::Unmount(_) => Self::Mount,
            _ => Self::Snapshot,
        }
    }

    pub fn allows(self, request: &Request) -> bool {
        Self::of(request) == self
    }
}

/// What came of one connection.
#[derive(Debug, PartialEq, Eq)]
pub enum Served {
    Done(&'static str),
    Refused(WireError),
}

/// A line, its end, and one byte more, which says that something follows.
const MOST_READ: u64 = MAX_LINE as u64 + 2;

/// The whole request: one line, with its end, and nothing after it.
pub(crate) fn read_request(input: impl Read) -> Result<String, WireError> {
    let mut bytes = Vec::new();
    input
        .take(MOST_READ)
        .read_to_end(&mut bytes)
        .map_err(|_| WireError::Malformed("the request could not be read"))?;
    if bytes.len() > MAX_LINE + 1 {
        return Err(WireError::TooLong);
    }
    let text = String::from_utf8(bytes).map_err(|_| WireError::Malformed("text"))?;
    match text.strip_suffix('\n') {
        Some(line) if !line.contains('\n') => Ok(line.to_owned()),
        _ => Err(WireError::Trailing),
    }
}

fn answer<R: SnapshotRunner + Inventory>(runner: &mut R, request: &Request) -> String {
    let outcome = |result: Result<String, _>| result.unwrap_or_else(reply::error);
    match request {
        Request::Inspect(origin) => outcome(runner.inspect(origin).map(|f| reply::inspection(&f))),
        Request::Create(plan) => outcome(runner.create(plan).map(|s| reply::snap(&s))),
        Request::Activate(snap) => outcome(runner.activate(snap).map(|()| reply::unit())),
        Request::Mount { snap, fs, at } => outcome(
            runner
                .mount(snap, at, mount_options(*fs))
                .map(|()| reply::unit()),
        ),
        Request::Usage(snap) => outcome(runner.usage(snap).map(|u| reply::usage(&u))),
        Request::Unmount(at) => outcome(runner.unmount(at).map(|()| reply::unit())),
        Request::Remove(snap) => outcome(runner.remove(snap).map(|()| reply::unit())),
        Request::List => outcome(runner.list().map(|items| reply::list(&items))),
        Request::Find { vg, lv } => outcome(runner.find(vg, lv).map(|f| reply::found(f.as_ref()))),
    }
}

/// One connection. `input` must end when the client has said it is done (the read side of a socket
/// the client shut down for writing), with a time limit set by the caller.
pub fn serve<R: SnapshotRunner + Inventory>(
    class: Class,
    input: impl Read,
    mut output: impl Write,
    runner: &mut R,
) -> io::Result<Served> {
    let request = read_request(input)
        .and_then(|line| Request::decode(&line))
        .and_then(|request| {
            if class.allows(&request) {
                Ok(request)
            } else {
                Err(WireError::NotForThisClass)
            }
        });
    match request {
        Err(why) => {
            output.write_all(reply::error(sysdeck_backup_snap::RunnerError::Failed).as_bytes())?;
            Ok(Served::Refused(why))
        }
        Ok(request) => {
            output.write_all(answer(runner, &request).as_bytes())?;
            Ok(Served::Done(request.verb()))
        }
    }
}
