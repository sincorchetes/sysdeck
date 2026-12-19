//! Checking, forgetting and pruning, behind the guards of `docs/design/backups.md`.

use super::{RusticRepository, errors, guard, hex, repo_id};
use crate::{
    error::RepoError,
    id::SnapshotId,
    info::{CheckReport, CheckScope},
    retention::{
        Forgotten, KeepPolicy, Planned, PruneSummary, RepoPin, Retention, RetentionPlan, Skip,
    },
};
use rustic_core::{
    CheckOptions, KeepOptions, OpenStatus, PruneOptions, ReadSubsetOption, Repository, jiff::Zoned,
    repofile::SnapshotFile,
};
use std::collections::BTreeMap;

pub(super) fn check(
    repo: &Repository<OpenStatus>,
    scope: CheckScope,
) -> Result<CheckReport, RepoError> {
    let options = match scope {
        CheckScope::Structure => CheckOptions::default(),
        CheckScope::ReadData(100) => CheckOptions::default().read_data(true),
        // The library would take 0 as "read nothing" and report a clean check: never asked.
        CheckScope::ReadData(0 | 101..) => {
            return Err(RepoError::InvalidInput("percent is 1 to 100"));
        }
        CheckScope::ReadData(percent) => CheckOptions::default()
            .read_data(true)
            .read_data_subset(ReadSubsetOption::Percentage(f64::from(percent))),
    };
    let results = repo.check(options).map_err(errors::repository)?;
    let mut report = CheckReport::default();
    for (level, _) in &results.0 {
        // The level type is not exported by the library, but its `Debug` names are its variants.
        if format!("{level:?}") == "Error" {
            report.errors = report.errors.saturating_add(1);
        } else {
            report.warnings = report.warnings.saturating_add(1);
        }
    }
    Ok(report)
}

fn keep_options(policy: &KeepPolicy) -> KeepOptions {
    let count = |n: u32| i32::try_from(n).ok().filter(|&n| n > 0);
    KeepOptions::default()
        .keep_last(count(policy.last()))
        .keep_daily(count(policy.daily()))
        .keep_weekly(count(policy.weekly()))
        .keep_monthly(count(policy.monthly()))
        .keep_yearly(count(policy.yearly()))
}

/// What the policy forgets, group by group (host and paths), newest kept per the policy.
fn to_forget(
    snapshots: Vec<SnapshotFile>,
    policy: &KeepPolicy,
) -> Result<(Vec<SnapshotId>, u32), RepoError> {
    let mut groups: BTreeMap<(String, Vec<String>), Vec<SnapshotFile>> = BTreeMap::new();
    for snapshot in snapshots {
        let paths = (&snapshot.paths).into_iter().cloned().collect();
        groups
            .entry((snapshot.hostname.clone(), paths))
            .or_default()
            .push(snapshot);
    }
    let keep = keep_options(policy);
    let now = Zoned::now();
    let (mut forget, mut kept) = (Vec::new(), 0_u32);
    for group in groups.into_values() {
        for decided in keep.apply(group, &now).map_err(errors::repository)? {
            if decided.keep {
                kept = kept.saturating_add(1);
            } else {
                forget.push(SnapshotId::new(&hex(&decided.snapshot.id))?);
            }
        }
    }
    forget.sort();
    Ok((forget, kept))
}

/// The plan, with the repository held shared for as long as it takes to read: a backup does not
/// stop it, and a retention run, which holds it exclusively, does (`Skip::Locked`).
pub(super) fn plan(
    this: &RusticRepository,
    policy: &KeepPolicy,
    pin: &RepoPin,
) -> Result<Planned, RepoError> {
    match guard::Hold::take(&this.path, guard::Mode::Shared) {
        Ok(Some(_held)) => plan_held(this, policy, pin),
        Ok(None) => Ok(Planned::Skipped(Skip::Locked)),
        Err(RepoError::Unavailable | RepoError::NotARepository) => {
            Ok(Planned::Skipped(Skip::Unreachable))
        }
        Err(other) => Err(other),
    }
}

/// The guards, then the policy. The caller holds the repository.
fn plan_held(
    this: &RusticRepository,
    policy: &KeepPolicy,
    pin: &RepoPin,
) -> Result<Planned, RepoError> {
    let repo = match this.open_now() {
        Ok(repo) => repo,
        Err(RepoError::Unavailable | RepoError::NotARepository) => {
            return Ok(Planned::Skipped(Skip::Unreachable));
        }
        Err(other) => return Err(other),
    };
    if let Some(skip) = guard::first_failure(&this.path, &repo_id(&repo)?, pin)? {
        return Ok(Planned::Skipped(skip));
    }
    if !check(&repo, CheckScope::Structure)?.is_clean() {
        return Ok(Planned::Skipped(Skip::CheckFailed));
    }
    let all = repo.get_all_snapshots().map_err(errors::repository)?;
    let total = all.len();
    let (forget, kept) = to_forget(all, policy)?;
    if total > 0 && forget.len() == total {
        return Ok(Planned::Skipped(Skip::WouldForgetAll));
    }
    Ok(Planned::Ready(RetentionPlan::new(
        *policy,
        pin.clone(),
        forget,
        kept,
    )))
}

/// Forgets and prunes, **alone**: the repository is held exclusively from the plan that is made
/// again to the end of the prune, so no backup, check or read runs on it meanwhile. A backup that
/// is running makes this `Skip::Locked`, and nothing is deleted.
pub(super) fn apply(
    this: &RusticRepository,
    plan_read: &RetentionPlan,
) -> Result<Retention, RepoError> {
    let alone = match guard::Hold::take(&this.path, guard::Mode::Exclusive) {
        Ok(alone) => alone,
        Err(RepoError::Unavailable | RepoError::NotARepository) => {
            return Ok(Retention::Skipped(Skip::Unreachable));
        }
        Err(other) => return Err(other),
    };
    let Some(_alone) = alone else {
        return Ok(Retention::Skipped(Skip::Locked));
    };
    let now = plan_held(this, plan_read.policy(), plan_read.pin())?;
    if let Err(skip) = plan_read.confirm(now) {
        return Ok(Retention::Skipped(skip));
    }
    let repo = this.open_now()?;
    let ids = repo
        .get_all_snapshots()
        .map_err(errors::repository)?
        .iter()
        .filter(|s| plan_read.forget().iter().any(|f| f.as_str() == hex(&s.id)))
        .map(|s| s.id)
        .collect::<Vec<_>>();
    repo.delete_snapshots(&ids).map_err(errors::repository)?;
    let options = PruneOptions::default();
    let prune_plan = repo.prune_plan(&options).map_err(errors::repository)?;
    let pruned = PruneSummary {
        packs_removed: prune_plan.stats.packs_to_delete.remove,
        bytes_removed: prune_plan.stats.size_to_delete.remove,
    };
    repo.prune(&options, prune_plan)
        .map_err(errors::repository)?;
    Ok(Retention::Applied {
        forgotten: plan_read.forget().to_vec(),
        pruned,
    })
}

/// Forgets one snapshot, **alone** and under the guards that need no policy; no prune.
pub(super) fn forget(
    this: &RusticRepository,
    id: &SnapshotId,
    pin: &RepoPin,
) -> Result<Forgotten, RepoError> {
    let alone = match guard::Hold::take(&this.path, guard::Mode::Exclusive) {
        Ok(alone) => alone,
        Err(RepoError::Unavailable | RepoError::NotARepository) => {
            return Ok(Forgotten::Skipped(Skip::Unreachable));
        }
        Err(other) => return Err(other),
    };
    let Some(_alone) = alone else {
        return Err(RepoError::Busy);
    };
    let repo = this.open_now()?;
    if let Some(skip) = guard::first_failure(&this.path, &repo_id(&repo)?, pin)? {
        return Ok(Forgotten::Skipped(skip));
    }
    let found = repo
        .get_all_snapshots()
        .map_err(errors::repository)?
        .into_iter()
        .find(|s| hex(&s.id) == id.as_str())
        .ok_or(RepoError::NotFound)?;
    repo.delete_snapshots(&[found.id])
        .map_err(errors::repository)?;
    Ok(Forgotten::Done)
}
