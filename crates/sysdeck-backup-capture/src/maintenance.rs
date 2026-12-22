//! One round of maintenance, in the order that is safe: the snapshots of copies that lost something
//! (so that retention does not count them), the retention (which forgets what the policy says), the
//! prune of what no snapshot uses and of what a cut copy left, a check and, if the policy asks, a test that
//! a few random files of the latest snapshot read back whole. Each step holds the
//! repository alone and stops at the guards by itself; a step that finds it held by a copy
//! (`Busy`) or by a lock says so and the rest are not run: it is tried again later.

use sysdeck_backup_state::{How, Maintained, Verdict};

use sysdeck_backup_repo::{
    CheckReport, CheckScope, PruneSummary, Pruned, RepoError, RepoPin, Repository, Retention,
    Settled, Skip,
};

use crate::{
    integrity::{Tested, restore_test, unpredictable},
    policy::Policy,
};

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
    /// The restore test: random files of the latest snapshot read back whole.
    pub restored: Step<Tested>,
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
    /// What the round leaves for the service of the backups to read: when it ended, how, and what its
    /// check and its restore test said (a step that did not run says nothing).
    pub fn record(&self, at: u64) -> Maintained {
        // The structural check that the guards of retention and of prune run before they touch anything
        // is a check too: a repository that fails it never gets as far as the one of this round.
        let guard_failed = self.retention == Step::Skipped(Skip::CheckFailed)
            || self.pruned == Step::Skipped(Skip::CheckFailed);
        let check = match &self.checked {
            _ if guard_failed => Verdict::Failed,
            Step::Done(c) if c.is_clean() => Verdict::Ok,
            Step::Done(_) => Verdict::Failed,
            _ => Verdict::NotRun,
        };
        // A test that found nothing to read (a snapshot of nothing but empty or very big files) tested
        // nothing, and does not say that all is well.
        let restore = match &self.restored {
            Step::Done(t) if t.files == 0 => Verdict::NotRun,
            Step::Done(t) if t.failed == 0 => Verdict::Ok,
            Step::Done(_) => Verdict::Failed,
            _ => Verdict::NotRun,
        };
        let how = match self.outcome() {
            Outcome::Well => How::Well,
            Outcome::Later => How::Later,
            Outcome::Attention => How::Attention,
        };
        Maintained {
            at,
            how,
            check,
            restore,
        }
    }

    pub fn outcome(&self) -> Outcome {
        let guard = |skip: &Skip| *skip != Skip::Locked;
        let attention = matches!(&self.settled, Step::Done(s) if !s.kept.is_empty())
            || matches!(&self.retention, Step::Skipped(s) if guard(s))
            || matches!(&self.pruned, Step::Skipped(s) if guard(s))
            || matches!(&self.checked, Step::Done(c) if !c.is_clean())
            || matches!(&self.restored, Step::Done(t) if t.failed > 0);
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
        restored: Step::NotRun,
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
    if policy.restore_files > 0 {
        report.restored = Step::Done(restore_test(
            &*repo,
            policy.restore_files,
            &mut unpredictable,
        )?);
    }
    Ok(report)
}
