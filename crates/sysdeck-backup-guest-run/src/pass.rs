//! One pass of the freezer: from the line that asks for it to the one that says the guests are thawed.
//!
//! A state machine with **two doors and no thread**: [`Pass::begin`] decides, takes the lock, writes the
//! journal and freezes; [`Pass::finish`] thaws and writes the record. In between, whoever serves the
//! connection waits for the cycle with a timeout of [`Pass::deadline`]; when it runs out, **that** is the
//! watchdog, and it calls `finish`. Everything that waits goes through the [`Clock`], so the deadlines are
//! tried without waiting for them.

use sysdeck_backup_guest::{OnAgentFailure, Outcome, Plan, PlanError, Wanted, Why, plan};
use sysdeck_backup_snap::RunId;
use sysdeck_libvirt::{DomainUuid, Hypervisor};

use crate::{
    clock::Clock,
    gather::{Unreachable, gather},
    host::Host,
    journal::Journal,
    place::VolumeOfRun,
    statedir::{FsError, Lock, StateDir},
};

/// No machine is frozen once this long has passed since the first one: the rest of the window is for the
/// snapshot and the thaw.
pub const FREEZE_WINDOW_MS: u64 = 15_000;
/// The watchdog thaws this long after the first freeze. It bounds **when the thaw starts**, not when it
/// ends: each call of the client has its own budget.
pub const HOLD_MS: u64 = 30_000;
pub const THAW_TRIES: u32 = 3;
pub const THAW_PAUSE_MS: u64 = 1_000;

const RECORD: &str = "last";
const RECORD_MODE: u32 = 0o644;

/// What a pass is asked.
pub struct Request<'a> {
    pub run: RunId,
    /// The volume that this run snapshots.
    pub volume: VolumeOfRun,
    /// The machines of the profile, in its order.
    pub wanted: Vec<Wanted>,
    /// The folder of the journal and of the lock (`RuntimeDirectory=`).
    pub runtime: &'a StateDir,
    /// The folder of the record (`StateDirectory=`).
    pub state: &'a StateDir,
}

/// Why there is no pass. Nothing was frozen and nothing is left held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Another process holds the id of the run.
    Busy,
    /// Libvirt could not say what the machines are: the run must not go on as if it had.
    Unavailable(Unreachable),
    /// The folder of the unit could not give the lock.
    Journal(FsError),
    /// What was asked is not a profile (a machine twice, too many).
    Plan(PlanError),
}

/// What the cycle is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// These many machines are frozen: take the snapshot and say so.
    Ready { frozen: usize },
    /// Nothing is to be frozen: take the snapshot.
    Nothing,
    /// The run must not go on, and why for each machine that says so. Nothing is left frozen.
    Abort(Vec<(DomainUuid, Why)>),
}

/// How a pass that is open ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The cycle said so, in time: the snapshot was made inside the window.
    Thawed,
    /// The connection closed: the cycle is gone, and no copy is to be believed.
    ConnectionClosed,
    /// The watchdog: the snapshot may have been made after the thaw.
    Deadline,
}

pub struct Pass<'a, H: Hypervisor + ?Sized, C: Clock> {
    libvirt: &'a H,
    clock: &'a C,
    runtime: &'a StateDir,
    state: &'a StateDir,
    run: RunId,
    wanted: Vec<Wanted>,
    verdict: Verdict,
    /// What became of each machine of the profile, in its order.
    outcomes: Vec<(DomainUuid, Outcome)>,
    /// Frozen now.
    frozen: Vec<DomainUuid>,
    /// Frozen, or maybe, and a thaw failed: they stay in the journal for the sweep.
    stuck: Vec<DomainUuid>,
    /// Why the run must stop, machine by machine; empty while it may go on.
    abort: Vec<(DomainUuid, Why)>,
    started_ms: Option<u64>,
    open: bool,
    record_failed: bool,
    _lock: Option<Lock>,
    /// The lock of all the passes of the machine (`GUESTS`).
    _guests: Option<Lock>,
}

/// A machine that the pass left out without having done anything to it: the record keeps what it said.
/// The lock that one pass of the machine holds at a time. Not the name of a run: the sweep
/// leaves it alone.
pub(crate) const GUESTS: &str = "guests.lock";

pub(crate) const UNTOUCHED: Outcome =
    Outcome::Skipped(sysdeck_backup_guest::Skipped::NothingOnTheRun);

impl<'a, H: Hypervisor + ?Sized, C: Clock> Pass<'a, H, C> {
    /// Decides and, if there is something to freeze, freezes it.
    pub fn begin<X: Host>(
        libvirt: &'a H,
        host: &X,
        clock: &'a C,
        request: Request<'a>,
    ) -> Result<Self, Refused> {
        let Request {
            run,
            volume,
            wanted,
            runtime,
            state,
        } = request;
        let busy = |error| match error {
            FsError::Busy => Refused::Busy,
            other => Refused::Journal(other),
        };
        // One pass at a time on the machine, whatever its run: two runs over the same guest
        // thawed each other, and the second freeze of a frozen guest fails and thaws it, so the
        // first took its snapshot of a running guest and called it frozen (finding A-33 of the
        // audit of 2026-12-29). Held to the end of the pass, the record included.
        let guests = runtime.lock(GUESTS).map_err(busy)?;
        let lock = Journal::new(runtime, run).hold().map_err(busy)?;
        let seen = gather(libvirt, host, &volume, &wanted).map_err(Refused::Unavailable)?;
        let plan = plan(&wanted, &seen).map_err(Refused::Plan)?;
        let mut pass = Self {
            libvirt,
            clock,
            runtime,
            state,
            run,
            outcomes: planned(&plan),
            wanted,
            verdict: Verdict::Nothing,
            frozen: Vec::new(),
            stuck: Vec::new(),
            abort: Vec::new(),
            started_ms: None,
            open: false,
            record_failed: false,
            _lock: Some(lock),
            _guests: Some(guests),
        };
        pass.freeze_all(&plan);
        Ok(pass)
    }

    pub fn verdict(&self) -> &Verdict {
        &self.verdict
    }

    /// The moment, on the clock of the pass, when the watchdog thaws; `None` if nothing is frozen.
    pub fn deadline(&self) -> Option<u64> {
        self.open
            .then(|| self.started_ms.map(|start| start.saturating_add(HOLD_MS)))
            .flatten()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// What became of each machine, as the record will say it.
    pub fn outcomes(&self) -> &[(DomainUuid, Outcome)] {
        &self.outcomes
    }

    /// The record could not be written (the pass went on: the copy matters more).
    pub fn record_failed(&self) -> bool {
        self.record_failed
    }

    /// Thaws what is frozen and writes the record. A pass that is not open does nothing.
    pub fn finish(&mut self, ended: Ended) {
        if !self.open {
            return;
        }
        self.thaw_all();
        let degraded = match ended {
            Ended::Thawed => None,
            Ended::Deadline => Some(Why::TimedOut),
            Ended::ConnectionClosed => Some(Why::Failed),
        };
        if let Some(why) = degraded {
            for (_, outcome) in &mut self.outcomes {
                if matches!(outcome, Outcome::Frozen { .. }) {
                    *outcome = Outcome::CrashConsistent(why);
                }
            }
        }
        self.close();
    }

    /// The machines that may be frozen now, as the journal says them.
    fn may_be_frozen(&self) -> Vec<DomainUuid> {
        let mut all = self.frozen.clone();
        all.extend(&self.stuck);
        all
    }

    fn journal(&self) -> Journal<'a> {
        Journal::new(self.runtime, self.run)
    }

    fn policy(&self, uuid: DomainUuid) -> OnAgentFailure {
        self.wanted
            .iter()
            .find(|each| each.uuid == uuid)
            .map_or(OnAgentFailure::Abort, |each| each.on_agent_failure)
    }

    pub(crate) fn set(&mut self, uuid: DomainUuid, outcome: Outcome) {
        if let Some(line) = self.outcomes.iter_mut().find(|(who, _)| *who == uuid) {
            line.1 = outcome;
        }
    }
}

impl<H: Hypervisor + ?Sized, C: Clock> Drop for Pass<'_, H, C> {
    /// A pass that goes away holding frozen machines thaws them: the cycle is not there to ask.
    fn drop(&mut self) {
        self.finish(Ended::ConnectionClosed);
    }
}

/// What the plan says of each machine, before anything is done.
fn planned(plan: &Plan) -> Vec<(DomainUuid, Outcome)> {
    plan.items()
        .iter()
        .map(|item| (item.uuid, Outcome::from(item.action)))
        .collect()
}

mod closing;
mod freezing;

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod tests_errors;

#[cfg(test)]
mod tests_flow;

#[cfg(test)]
mod tests_edges;
