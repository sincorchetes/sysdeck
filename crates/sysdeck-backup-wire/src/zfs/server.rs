//! The class's side: read one request until the end, check it, do it with the runner, write one reply.
//! A class serves only the verbs of its job (`zfs-snapshot` and `zfs-mount`); anything else, and anything
//! that is not exactly one well-formed line, gets `ERR failed` and the runner is not called.

use std::io::{self, Read, Write};
use std::path::Path;

use sysdeck_backup_snap::RunnerError;
use sysdeck_backup_zfs::ZfsRunner;

use super::{reply, request::ZfsRequest};
use crate::{
    error::WireError,
    reply as lines,
    server::{Class, Served, read_request},
};

fn answer<R: ZfsRunner>(runner: &mut R, request: &ZfsRequest) -> String {
    let unit = |result: Result<(), RunnerError>| result.map(|()| lines::unit());
    let outcome = |result: Result<String, RunnerError>| result.unwrap_or_else(lines::error);
    match request {
        ZfsRequest::Inspect(dataset) => outcome(
            runner
                .inspect(dataset)
                .map(|found| reply::inspection(&found)),
        ),
        ZfsRequest::Create { dataset, name } => outcome(
            runner
                .create(dataset, name)
                .map(|made| reply::snapshot(&made)),
        ),
        ZfsRequest::Hold(snap) => outcome(unit(runner.hold(snap))),
        ZfsRequest::Release(snap) => outcome(unit(runner.release(snap))),
        ZfsRequest::Destroy(snap) => outcome(unit(runner.destroy(snap))),
        ZfsRequest::Ours(dataset) => outcome(runner.ours(dataset).and_then(|found| {
            if found.len() > reply::MAX_OURS {
                Err(RunnerError::Failed)
            } else {
                Ok(reply::ours(&found))
            }
        })),
        ZfsRequest::Mount { snap, at } => outcome(unit(runner.mount(snap, Path::new(at)))),
        ZfsRequest::Unmount(at) => outcome(unit(runner.unmount(at))),
    }
}

/// One connection. `input` must end when the client has said it is done, with a time limit set by the
/// caller. `class` is `ZfsSnapshot` or `ZfsMount`; the other classes serve nothing here.
pub fn serve_zfs<R: ZfsRunner>(
    class: Class,
    input: impl Read,
    mut output: impl Write,
    runner: &mut R,
) -> io::Result<Served> {
    let request = read_request(input)
        .and_then(|line| ZfsRequest::decode(&line))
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
