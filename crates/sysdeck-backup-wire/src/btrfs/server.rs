//! The class's side: read one request until the end, check it, do it with the runner, write one reply.
//! A class serves only the verbs of its job (`btrfs-snapshot` and `btrfs-mount`); anything else, and
//! anything that is not exactly one well-formed line, gets `ERR failed` and the runner is not called.

use std::io::{self, Read, Write};

use sysdeck_backup_btrfs::BtrfsRunner;
use sysdeck_backup_snap::RunnerError;

use super::{
    reply::{self, MAX_MOUNTED, MAX_OURS},
    request::BtrfsRequest,
};
use crate::{
    error::WireError,
    reply as lines,
    server::{Class, Served, read_request},
};

fn answer<R: BtrfsRunner>(runner: &mut R, request: &BtrfsRequest) -> String {
    let unit = |result: Result<(), RunnerError>| result.map(|()| lines::unit());
    let outcome = |result: Result<String, RunnerError>| result.unwrap_or_else(lines::error);
    match request {
        BtrfsRequest::Inspect { top, fs, subvolume } => outcome(
            runner
                .inspect(top, fs, subvolume)
                .map(|found| reply::inspection(&found)),
        ),
        BtrfsRequest::Create {
            top,
            fs,
            subvolume,
            pin,
            name,
        } => outcome(
            runner
                .create(top, fs, subvolume, pin, name)
                .map(|made| reply::snapshot(&made)),
        ),
        BtrfsRequest::Destroy { top, snap } => outcome(unit(runner.destroy(top, snap))),
        BtrfsRequest::Ours { top, fs } => outcome(runner.ours(top, fs).and_then(|found| {
            if found.len() > MAX_OURS {
                Err(RunnerError::Failed)
            } else {
                Ok(reply::ours(&found))
            }
        })),
        BtrfsRequest::MountTop { fs, at } => outcome(unit(runner.mount_top(fs, at))),
        BtrfsRequest::MountSnapshot { top, snap, at } => {
            outcome(unit(runner.mount_snapshot(top, snap, at)))
        }
        BtrfsRequest::Unmount(at) => outcome(unit(runner.unmount(at))),
        BtrfsRequest::Mounted(dir) => outcome(runner.mounted(dir).and_then(|found| {
            if found.len() > MAX_MOUNTED {
                return Err(RunnerError::Failed);
            }
            reply::mounted(&found).map_err(|_| RunnerError::Failed)
        })),
    }
}

/// One connection. `input` must end when the client has said it is done, with a time limit set by the
/// caller. `class` is `BtrfsSnapshot` or `BtrfsMount`; the other classes serve nothing here.
pub fn serve_btrfs<R: BtrfsRunner>(
    class: Class,
    input: impl Read,
    mut output: impl Write,
    runner: &mut R,
) -> io::Result<Served> {
    let request = read_request(input)
        .and_then(|line| BtrfsRequest::decode(&line))
        .and_then(|request| {
            if request.class() == class {
                Ok(request)
            } else {
                Err(WireError::NotForThisClass)
            }
        });
    match request {
        Err(why) => {
            output.write_all(lines::error(RunnerError::Failed).as_bytes())?;
            Ok(Served::Refused(why))
        }
        Ok(request) => {
            output.write_all(answer(runner, &request).as_bytes())?;
            Ok(Served::Done(request.verb()))
        }
    }
}
