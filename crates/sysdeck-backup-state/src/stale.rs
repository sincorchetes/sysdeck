//! Whether the maintenance has **stopped**: no round of it has looked at the data for too long, which is
//! the one thing that leaves every other alarm of the integrity (the check, the restore test, the summary,
//! the bar) blind, because they only speak when a round ends. The timer is weekly and catches up when the
//! machine was off (`Persistent=`), so two periods is what a missed week, or a laptop that was away, does
//! not reach; a round that always finds the repository held by a copy, a timer that died and a setup that
//! was never finished do.
//!
//! A pure function of the time it is given, like `late`: a test owns the clock. A time in the future (the
//! clock was set back) is as if it were now, and never a reason to say that something stopped.

/// How long without a round of maintenance that ran before it is said to have stopped: two weeks, twice the
/// period of its timer.
pub const STALE_AFTER: u64 = 14 * 24 * 60 * 60;

/// Whether `now` is **more** than `STALE_AFTER` after `reference`, the end of the last round that ran or,
/// when none ever did, the moment the repository was pinned. Exactly two weeks is not yet.
pub fn stale(now: u64, reference: u64) -> bool {
    now.saturating_sub(reference) > STALE_AFTER
}

/// What the age of the maintenance is counted from: the word that the last round left, else the time of the
/// pin of the repository (when it was set up), else nothing, and then no maintenance is expected.
pub fn reference(left_at: Option<u64>, pinned_at: Option<u64>) -> Option<u64> {
    left_at.or(pinned_at)
}

/// The pin of the repository, a file of root's that the tool of the custody makes when it sets the repository
/// up. The service of the backups reads only **its time**, never what it says, as the reference of a
/// maintenance that never ran. The program that writes it (`sysdeck-backup-capture`) says the same path, and
/// a test of that crate keeps the two together.
pub const REPOSITORY_PIN_FILE: &str = "/etc/sysdeck/backup-repository-pin";
