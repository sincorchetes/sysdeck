//! Forgetting and pruning, which delete data: an explicit policy, a plan to read before
//! anything happens, and guards that turn an unsafe destination into `Skipped`, never a delete
//! (`docs/design/backups.md`, "Never prune or forget on a repository we cannot trust").

use crate::{
    error::RepoError,
    id::{RepoId, SnapshotId},
    limits::MAX_KEEP,
};

/// How many snapshots to keep, per group of host and paths: the newest `last`, and the newest
/// of each of the last `daily` days, `weekly` weeks, `monthly` months and `yearly` years.
/// Every count is at most [`MAX_KEEP`] and at least one is not zero: a policy that keeps
/// nothing is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeepPolicy {
    last: u32,
    daily: u32,
    weekly: u32,
    monthly: u32,
    yearly: u32,
}

impl KeepPolicy {
    pub fn new(
        last: u32,
        daily: u32,
        weekly: u32,
        monthly: u32,
        yearly: u32,
    ) -> Result<Self, RepoError> {
        let counts = [last, daily, weekly, monthly, yearly];
        if counts.iter().any(|&n| n > MAX_KEEP) {
            return Err(RepoError::InvalidInput("a keep count is over the limit"));
        }
        if counts.iter().all(|&n| n == 0) {
            return Err(RepoError::InvalidInput("the policy keeps nothing"));
        }
        Ok(Self {
            last,
            daily,
            weekly,
            monthly,
            yearly,
        })
    }

    pub fn last(&self) -> u32 {
        self.last
    }

    pub fn daily(&self) -> u32 {
        self.daily
    }

    pub fn weekly(&self) -> u32 {
        self.weekly
    }

    pub fn monthly(&self) -> u32 {
        self.monthly
    }

    pub fn yearly(&self) -> u32 {
        self.yearly
    }
}

/// What the caller stored when the repository was made: which repository it must be and on
/// which device its folder lives (an empty folder under an unmounted disk has another one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoPin {
    pub id: RepoId,
    pub device: u64,
}

/// Why a retention run did nothing. Always safe: nothing was deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// The folder is gone or is not a repository now (a disk not mounted, not plugged).
    Unreachable,
    /// The repository's id is not the pinned one.
    WrongRepository,
    /// The marker file written at creation is missing or not ours (a folder in its place).
    MarkerMissing,
    /// The folder is on another device than the pinned one (not mounted).
    WrongDevice,
    /// Another writer holds a lock, or ours is left over.
    Locked,
    /// The structural check found errors.
    CheckFailed,
    /// The snapshots to forget are not the ones of the plan: it was read before a change.
    PlanChanged,
    /// The policy would forget every snapshot.
    WouldForgetAll,
}

/// What `forget` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forgotten {
    Done,
    /// A guard failed; nothing was deleted.
    Skipped(Skip),
}

/// The result of reading what a policy would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Planned {
    Ready(RetentionPlan),
    Skipped(Skip),
}

/// What a policy would forget now, to be read by a person or a program and then applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionPlan {
    policy: KeepPolicy,
    pin: RepoPin,
    forget: Vec<SnapshotId>,
    keep: u32,
}

impl RetentionPlan {
    pub(crate) fn new(
        policy: KeepPolicy,
        pin: RepoPin,
        forget: Vec<SnapshotId>,
        keep: u32,
    ) -> Self {
        Self {
            policy,
            pin,
            forget,
            keep,
        }
    }

    pub fn policy(&self) -> &KeepPolicy {
        &self.policy
    }

    pub fn pin(&self) -> &RepoPin {
        &self.pin
    }

    /// Whether what `now` says (the plan read again, right before acting) is this same plan.
    /// The one place where a stale or unguarded plan becomes a [`Skip`].
    pub fn confirm(&self, now: Planned) -> Result<(), Skip> {
        match now {
            Planned::Skipped(skip) => Err(skip),
            Planned::Ready(live) if live.forget == self.forget && live.pin == self.pin => Ok(()),
            Planned::Ready(_) => Err(Skip::PlanChanged),
        }
    }

    /// The snapshots that will be forgotten, in a fixed order.
    pub fn forget(&self) -> &[SnapshotId] {
        &self.forget
    }

    /// How many snapshots stay.
    pub fn keep(&self) -> u32 {
        self.keep
    }
}

/// What the prune after a forget removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PruneSummary {
    pub packs_removed: u64,
    pub bytes_removed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Retention {
    Applied {
        forgotten: Vec<SnapshotId>,
        pruned: PruneSummary,
    },
    Skipped(Skip),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_policy_must_keep_something_and_within_bounds() {
        assert!(KeepPolicy::new(0, 0, 0, 0, 0).is_err());
        assert!(KeepPolicy::new(0, 0, 0, 0, 1).is_ok());
        assert!(KeepPolicy::new(MAX_KEEP, MAX_KEEP, MAX_KEEP, MAX_KEEP, MAX_KEEP).is_ok());
        for n in 0..5 {
            let mut counts = [1; 5];
            counts[n] = MAX_KEEP + 1;
            let [a, b, c, d, e] = counts;
            assert!(KeepPolicy::new(a, b, c, d, e).is_err(), "count {n}");
        }
    }

    fn plan(forget: &[&str], device: u64) -> RetentionPlan {
        let id = |c: &str| SnapshotId::new(&c.repeat(64)).unwrap();
        let pin = RepoPin {
            id: RepoId::new(&"a".repeat(64)).unwrap(),
            device,
        };
        let policy = KeepPolicy::new(1, 0, 0, 0, 0).unwrap();
        RetentionPlan::new(policy, pin, forget.iter().map(|c| id(c)).collect(), 1)
    }

    #[test]
    fn a_plan_is_confirmed_only_by_the_same_plan() {
        let planned = plan(&["1", "2"], 7);
        assert_eq!(
            planned.confirm(Planned::Ready(plan(&["1", "2"], 7))),
            Ok(())
        );
        let others = [
            plan(&["1"], 7),
            plan(&["1", "2", "3"], 7),
            plan(&["1", "2"], 8),
        ];
        for other in others {
            assert_eq!(
                planned.confirm(Planned::Ready(other)),
                Err(Skip::PlanChanged)
            );
        }
        let skipped = planned.confirm(Planned::Skipped(Skip::Locked));
        assert_eq!(skipped, Err(Skip::Locked));
    }

    #[test]
    fn the_counts_are_read_back_in_order() {
        let policy = KeepPolicy::new(1, 2, 3, 4, 5).unwrap();
        let read = [
            policy.last(),
            policy.daily(),
            policy.weekly(),
            policy.monthly(),
            policy.yearly(),
        ];
        assert_eq!(read, [1, 2, 3, 4, 5]);
    }
}
