//! One round of maintenance, in the order that is safe: the snapshots of copies that lost something
//! (so that retention does not count them), the retention (which forgets what the policy says), the
//! prune of what no snapshot uses and of what a cut copy left, and a check. Each step holds the
//! repository alone and stops at the guards by itself; a step that finds it held by a copy
//! (`Busy`) or by a lock says so and the rest are not run: it is tried again later.

use sysdeck_backup_repo::{
    CheckReport, CheckScope, PruneSummary, Pruned, RepoError, RepoPin, Repository, Retention,
    Settled, Skip,
};

use crate::policy::Policy;

/// What became of one step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step<T> {
    Done(T),
    /// A copy or another run holds the repository.
    Busy,
    /// A guard failed; nothing was deleted.
    Skipped(Skip),
    /// Not asked for, or an earlier step stopped the round.
    NotRun,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub settled: Step<Settled>,
    /// How many snapshots the policy forgot.
    pub retention: Step<usize>,
    pub pruned: Step<PruneSummary>,
    pub checked: Step<CheckReport>,
}

/// The exit code: 0 when all went well, 75 (`EX_TEMPFAIL`) when only a run that holds the
/// repository stopped it, and 1 for anything that needs somebody to look: a guard, a snapshot
/// that could not be forgotten, a check that found errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Well,
    Later,
    Attention,
}

impl Report {
    pub fn outcome(&self) -> Outcome {
        let guard = |skip: &Skip| *skip != Skip::Locked;
        let attention = matches!(&self.settled, Step::Done(s) if !s.kept.is_empty())
            || matches!(&self.retention, Step::Skipped(s) if guard(s))
            || matches!(&self.pruned, Step::Skipped(s) if guard(s))
            || matches!(&self.checked, Step::Done(c) if !c.is_clean());
        let later = self.settled == Step::Busy
            || self.retention == Step::Busy
            || self.pruned == Step::Busy
            || self.retention == Step::Skipped(Skip::Locked)
            || self.pruned == Step::Skipped(Skip::Locked);
        match (attention, later) {
            (true, _) => Outcome::Attention,
            (false, true) => Outcome::Later,
            (false, false) => Outcome::Well,
        }
    }
}

/// `Ok(None)` when the step was held by a run: the round stops there.
fn held<T>(result: Result<T, RepoError>) -> Result<Option<T>, RepoError> {
    match result {
        Err(RepoError::Busy) => Ok(None),
        other => other.map(Some),
    }
}

pub fn run<R: Repository>(
    repo: &mut R,
    pin: &RepoPin,
    policy: &Policy,
) -> Result<Report, RepoError> {
    let mut report = Report {
        settled: Step::NotRun,
        retention: Step::NotRun,
        pruned: Step::NotRun,
        checked: Step::NotRun,
    };
    let Some(settled) = held(repo.settle_incomplete(pin))? else {
        report.settled = Step::Busy;
        return Ok(report);
    };
    report.settled = Step::Done(settled);
    if let Some(keep) = &policy.keep {
        report.retention = match repo.plan_retention(keep, pin)? {
            sysdeck_backup_repo::Planned::Skipped(skip) => Step::Skipped(skip),
            sysdeck_backup_repo::Planned::Ready(plan) => match held(repo.apply_retention(&plan))? {
                None => Step::Busy,
                Some(Retention::Applied { forgotten, .. }) => Step::Done(forgotten.len()),
                Some(Retention::Skipped(skip)) => Step::Skipped(skip),
            },
        };
        if !matches!(report.retention, Step::Done(_)) {
            return Ok(report);
        }
    }
    report.pruned = match held(repo.prune(pin))? {
        None => Step::Busy,
        Some(Pruned::Done(summary)) => Step::Done(summary),
        Some(Pruned::Skipped(skip)) => Step::Skipped(skip),
    };
    if !matches!(report.pruned, Step::Done(_)) {
        return Ok(report);
    }
    let scope = match policy.check_percent {
        0 => CheckScope::Structure,
        percent => CheckScope::read_data(percent)?,
    };
    report.checked = Step::Done(repo.check(scope)?);
    Ok(report)
}
