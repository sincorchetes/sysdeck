//! One connection, from the line that asks for the freeze to the line that says it is over.
//!
//! The order is the defence. The user is checked **first**, the whole line is read **before** the pass
//! begins (a client that stops in the middle of a sentence has nothing frozen to hold), and once the
//! machines are frozen the only thing the server does is wait for `thaw` with the clock of the pass:
//! the watchdog is the time that wait is given, so a silent client cannot delay it.

use sysdeck_backup_guest::{Outcome, Wanted};
use sysdeck_backup_snap::VolumeList;
use sysdeck_libvirt::Hypervisor;

use crate::{
    clock::Clock,
    host::Host,
    pass::{Ended, Pass, Refused, Request},
    place::VolumeOfRun,
    protocol::{Command, Refusal, Reply, parse_command},
    statedir::StateDir,
    wire::{Line, Wire, WireError},
};

/// The whole line of the client in this many milliseconds, counted from the accept.
pub const FIRST_LINE_MS: u64 = 2_000;
/// Each line of the unit, to be written in this many.
pub const WRITE_MS: u64 = 2_000;

/// What the server has, once for every connection.
pub struct Serving<'a, H: Hypervisor + ?Sized, X: Host, C: Clock> {
    pub libvirt: &'a H,
    pub host: &'a X,
    pub clock: &'a C,
    pub runtime: &'a StateDir,
    pub state: &'a StateDir,
    /// The volumes that may be backed up, from the file that root owns: the client names one, and it
    /// is **this** that says whether it is one and where it is.
    pub volumes: &'a VolumeList,
    /// The machines of the profile; `None` when the file of root could not be read as a profile (a
    /// request is then refused: nothing is frozen on a guess).
    pub profile: Option<&'a [Wanted]>,
    /// The only user that may ask (see [`crate::socket_owner`]).
    pub expected_uid: u32,
}

/// What became of the connection, for the journal of the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Served {
    /// The client went before it asked, or the line could not be read: nothing was done.
    Gone,
    /// Turned away before anything was done.
    Refused(Refusal),
    /// Answered, and nothing was left frozen (including `busy` and `unavailable`).
    Answered,
    /// There were frozen machines, and this is how it ended.
    Ended(Ended),
}

pub fn serve<W, H, X, C>(wire: &mut W, with: &Serving<'_, H, X, C>) -> Served
where
    W: Wire,
    H: Hypervisor + ?Sized,
    X: Host,
    C: Clock,
{
    if wire.peer_uid() != Some(with.expected_uid) {
        return refuse(wire, Refusal::Peer);
    }
    let line = match wire.read_line(FIRST_LINE_MS) {
        Ok(Line::Text(line)) => line,
        Ok(Line::Eof) | Err(WireError::Io) => return Served::Gone,
        Err(_) => return refuse(wire, Refusal::Command),
    };
    let Ok(Command::Freeze { run, source }) = parse_command(&line) else {
        return refuse(wire, Refusal::Command);
    };
    // Nothing comes before the answer: a client that pipelines its `thaw` is not following the protocol.
    if wire.pending() {
        return refuse(wire, Refusal::Command);
    }
    let Some(mount_point) = with.volumes.recorded_of(&source) else {
        return refuse(wire, Refusal::Volume);
    };
    let Some(profile) = with.profile else {
        return refuse(wire, Refusal::Profile);
    };
    let request = Request {
        run,
        volume: VolumeOfRun {
            source,
            mount_point: mount_point.to_owned(),
        },
        wanted: profile.to_vec(),
        runtime: with.runtime,
        state: with.state,
    };
    match Pass::begin(with.libvirt, with.host, with.clock, request) {
        Ok(pass) => hold(wire, pass, with.clock),
        Err(refused) => answer(wire, &reply_to(&refused)),
    }
}

/// The pass is begun: say what it decided and, if something is frozen, wait for the cycle.
fn hold<W, H, C>(wire: &mut W, mut pass: Pass<'_, H, C>, clock: &C) -> Served
where
    W: Wire,
    H: Hypervisor + ?Sized,
    C: Clock,
{
    let reply = Reply::from(pass.verdict());
    if !pass.is_open() {
        return answer(wire, &reply);
    }
    if wire.write_line(&reply.render(), WRITE_MS).is_err() {
        pass.finish(Ended::ConnectionClosed);
        return Served::Ended(Ended::ConnectionClosed);
    }
    let ended = wait_for_thaw(wire, &pass, clock);
    pass.finish(ended);
    let last = match ended {
        Ended::Thawed => Some(thawed(&pass)),
        Ended::Deadline => Some(Reply::Deadline),
        Ended::ConnectionClosed => None,
    };
    if let Some(last) = last {
        let _ = wire.write_line(&last.render(), WRITE_MS);
    }
    Served::Ended(ended)
}

/// Waits for `thaw` for as long as the pass says and not a moment more.
fn wait_for_thaw<W, H, C>(wire: &mut W, pass: &Pass<'_, H, C>, clock: &C) -> Ended
where
    W: Wire,
    H: Hypervisor + ?Sized,
    C: Clock,
{
    let Some(deadline) = pass.deadline() else {
        return Ended::ConnectionClosed;
    };
    let left = deadline.saturating_sub(clock.now_ms());
    match wire.read_line(left) {
        Ok(Line::Text(line)) if parse_command(&line) == Ok(Command::Thaw) => Ended::Thawed,
        Err(WireError::Timeout) => Ended::Deadline,
        _ => Ended::ConnectionClosed,
    }
}

/// `thawed`, or how many machines could not be thawed.
fn thawed<H: Hypervisor + ?Sized, C: Clock>(pass: &Pass<'_, H, C>) -> Reply {
    let stuck = pass
        .outcomes()
        .iter()
        .filter(|(_, outcome)| *outcome == Outcome::ThawFailed)
        .count();
    if stuck == 0 {
        Reply::Thawed
    } else {
        Reply::ThawFailed(stuck)
    }
}

fn reply_to(refused: &Refused) -> Reply {
    match refused {
        Refused::Busy => Reply::Busy,
        Refused::Unavailable(_) => Reply::Unavailable,
        Refused::Journal(_) => Reply::Refused(Refusal::State),
        Refused::Plan(_) => Reply::Refused(Refusal::Profile),
    }
}

fn refuse<W: Wire>(wire: &mut W, code: Refusal) -> Served {
    let _ = wire.write_line(&Reply::Refused(code).render(), WRITE_MS);
    Served::Refused(code)
}

fn answer<W: Wire>(wire: &mut W, reply: &Reply) -> Served {
    let _ = wire.write_line(&reply.render(), WRITE_MS);
    Served::Answered
}

#[cfg(test)]
mod fake;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_ends;
