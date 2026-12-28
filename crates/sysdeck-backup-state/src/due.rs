//! Is a copy due, is the volume late: pure functions of the time that they are given.
//!
//! A time that is in the future (the clock was wrong when it was written, or has been set back) is
//! not waited for: it is as if it had not been written. A wrong clock must not stop the backups.

use crate::{profile::Profile, state::VolumeState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    Yes,
    NotYet { in_seconds: u64 },
}

/// How long ago, or `None` if it is in the future.
fn ago(now: u64, then: u64) -> Option<u64> {
    now.checked_sub(then)
}

/// A copy is due when the last good one is as old as the interval, or there is none; **but** a run
/// that failed after the last good copy holds the next try back for the retry time, however old
/// that copy is. A skip (the destination was not there, another run held the repository) holds
/// nothing back: it is tried again at the next hour.
pub fn due(now: u64, state: &VolumeState, profile: &Profile) -> Due {
    let after_ok = |failed: &u64| state.ok.is_none_or(|ok| *failed > ok);
    let held = state
        .failed
        .filter(after_ok)
        .and_then(|failed| ago(now, failed))
        .and_then(|waited| left(profile.retry(), waited));
    if let Some(in_seconds) = held {
        return Due::NotYet { in_seconds };
    }
    let fresh = state
        .ok
        .and_then(|ok| ago(now, ok))
        .and_then(|age| left(profile.interval(), age));
    match fresh {
        Some(in_seconds) => Due::NotYet { in_seconds },
        None => Due::Yes,
    }
}

/// What is left of a wait, or `None` once it is over.
fn left(wait: u64, passed: u64) -> Option<u64> {
    wait.checked_sub(passed).filter(|left| *left > 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Late {
    No,
    /// For how long the volume has been without a good copy past the age that is allowed.
    Yes {
        for_seconds: u64,
    },
}

/// A volume is late when its last good copy, or, if it has none, the time it was first seen, is
/// older than `max_age`. A volume that nothing has ever seen is not late.
pub fn late(now: u64, state: &VolumeState, profile: &Profile) -> Late {
    let Some(age) = state.ok.or(state.since).and_then(|t| ago(now, t)) else {
        return Late::No;
    };
    match age.checked_sub(profile.max_age()).filter(|over| *over > 0) {
        Some(over) => Late::Yes { for_seconds: over },
        None => Late::No,
    }
}
