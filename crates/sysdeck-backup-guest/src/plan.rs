//! The decision: one [`Item`] for each machine of the profile, in the order of the profile.

use std::collections::HashSet;

use sysdeck_libvirt::DomainUuid;

use crate::{
    error::PlanError,
    seen::{Disk, MAX_DISKS, Placement, Seen},
    wanted::{MAX_DOMAINS, OnAgentFailure, Wanted},
};

/// Nothing to do, and nothing to say: no write can reach what the snapshot takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skipped {
    /// There is no guest in memory (off, paused, crashed): nothing writes its disks.
    NotRunning,
    /// Everything that it writes is known to be outside the volumes of the run.
    NothingOnTheRun,
}

/// Why a machine is not frozen as the profile wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// The profile names it and libvirt has no such machine now.
    Missing,
    /// Its disks are not the ones that were pinned.
    Changed,
    /// It writes somewhere that is not known, and nothing that is known to be on the run.
    Unplaced,
    /// Some of its disks are on a volume of the run and some are not (or are not known).
    Partial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Freeze its file systems before the snapshot. `partial` when the profile accepted that some of
    /// its disks are not on the run.
    Freeze {
        partial: bool,
    },
    Skip(Skipped),
    /// It is not frozen; the run goes on and says so.
    CrashConsistent(Cause),
    /// The run does not go on.
    Abort(Cause),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub uuid: DomainUuid,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    items: Vec<Item>,
}

impl Plan {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// The machines to freeze, in the order of the profile.
    pub fn to_freeze(&self) -> Vec<DomainUuid> {
        self.items
            .iter()
            .filter(|item| matches!(item.action, Action::Freeze { .. }))
            .map(|item| item.uuid)
            .collect()
    }

    /// What stops the run, with the machine that does it.
    pub fn aborts(&self) -> Vec<(DomainUuid, Cause)> {
        self.items
            .iter()
            .filter_map(|item| match item.action {
                Action::Abort(cause) => Some((item.uuid, cause)),
                _ => None,
            })
            .collect()
    }

    /// The machines that the run goes on without freezing, and why.
    pub fn crash_consistent(&self) -> Vec<(DomainUuid, Cause)> {
        self.items
            .iter()
            .filter_map(|item| match item.action {
                Action::CrashConsistent(cause) => Some((item.uuid, cause)),
                _ => None,
            })
            .collect()
    }

    /// May the run begin? No machine stops it.
    pub fn may_go_on(&self) -> bool {
        self.aborts().is_empty()
    }
}

/// The plan for the machines of the profile, given what was seen of them. A machine that was seen
/// and is not in the profile is not looked at.
pub fn plan(wanted: &[Wanted], seen: &[Seen]) -> Result<Plan, PlanError> {
    if wanted.len() > MAX_DOMAINS {
        return Err(PlanError::TooManyDomains);
    }
    let mut known = HashSet::new();
    for each in wanted {
        if !known.insert(each.uuid) {
            return Err(PlanError::DuplicateWanted(each.uuid));
        }
    }
    let mut read = HashSet::new();
    for each in seen {
        if !read.insert(each.uuid) {
            return Err(PlanError::DuplicateSeen(each.uuid));
        }
        if each.disks.len() > MAX_DISKS {
            return Err(PlanError::TooManyDisks(each.uuid));
        }
    }
    let items = wanted
        .iter()
        .map(|each| Item {
            uuid: each.uuid,
            action: decide(each, seen.iter().find(|s| s.uuid == each.uuid)),
        })
        .collect();
    Ok(Plan { items })
}

fn decide(wanted: &Wanted, seen: Option<&Seen>) -> Action {
    let Some(seen) = seen else {
        return degrade(Cause::Missing, wanted.on_agent_failure);
    };
    if !seen.running {
        return Action::Skip(Skipped::NotRunning);
    }
    if seen.pin_now != wanted.pin {
        return degrade(Cause::Changed, wanted.on_agent_failure);
    }
    let written: Vec<&Disk> = seen.disks.iter().filter(|disk| disk.writable).collect();
    let on_run = written
        .iter()
        .filter(|disk| matches!(disk.placement, Placement::OnRun(_)))
        .count();
    let outside = written
        .iter()
        .filter(|disk| disk.placement == Placement::OutsideRun)
        .count();
    let unplaced = written.len().saturating_sub(on_run.saturating_add(outside));
    match (on_run, outside, unplaced) {
        (0, _, 0) => Action::Skip(Skipped::NothingOnTheRun),
        (0, _, _) => degrade(Cause::Unplaced, wanted.on_agent_failure),
        (_, 0, 0) => Action::Freeze { partial: false },
        // Not a failure of the agent: the machine is spread over more than the run covers. What the
        // administrator accepted is the only way through, whatever `on_agent_failure` says.
        _ if wanted.accept_inconsistent => Action::Freeze { partial: true },
        _ => Action::Abort(Cause::Partial),
    }
}

fn degrade(cause: Cause, policy: OnAgentFailure) -> Action {
    match policy {
        OnAgentFailure::Continue => Action::CrashConsistent(cause),
        OnAgentFailure::Abort => Action::Abort(cause),
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_input;
