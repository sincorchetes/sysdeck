//! What `Status` says of the calendar: one line for each source of the list (a volume, `vg/lv`, or a ZFS dataset, `zfs:pool/dataset`), from the records that
//! the runs and the calendar leave, with the **same** `due` and `late` that `sysdeck-backup-schedule`
//! decides by, so that what is shown is what will be done.
//!
//! `calendar <source> state=<word> late=<no|seconds> ok=<time|-> failed=<time|-> last=<time|-> next=<now|seconds>`
//!
//! `state` is how the **last attempt** ended (`new`, `current`, `offline`, `busy`, `failing`,
//! `pin-error`): a disk that is away is `offline` and a repository that is not the pinned one is
//! `pin-error`, never the same word. `late` is apart, for how many seconds the last good copy is
//! past its age. `next` is how long until a copy is due again. After them, one line for the maintenance of
//! the repository (`maintenance_line`).

use std::path::Path;

use sysdeck_backup_snap::{LvmName, Source, VolumeList};
use sysdeck_core::backups::summary::Maintenance;

use crate::summary::{MaintenanceFiles, judge};
use sysdeck_backup_state::{
    Due, Late, Profile, VolumeState, due, late, load_profile, read_maintained, read_of, standing,
};

fn time(value: Option<u64>) -> String {
    value.map_or_else(|| "-".to_owned(), |t| t.to_string())
}

pub fn line(
    vg: &LvmName,
    lv: &LvmName,
    state: &VolumeState,
    profile: &Profile,
    now: u64,
) -> String {
    line_of(&Source::lvm(vg, lv), state, profile, now)
}

/// The line of any source: `vg/lv` or `zfs:pool/dataset`.
pub fn line_of(source: &Source, state: &VolumeState, profile: &Profile, now: u64) -> String {
    let late = match late(now, state, profile) {
        Late::No => "no".to_owned(),
        Late::Yes { for_seconds } => for_seconds.to_string(),
    };
    let next = match due(now, state, profile) {
        Due::Yes => "now".to_owned(),
        Due::NotYet { in_seconds } => in_seconds.to_string(),
    };
    format!(
        "calendar {source} state={} late={late} ok={} failed={} last={} next={next}",
        standing(state).word(),
        time(state.ok),
        time(state.failed),
        time(state.last.map(|(at, _)| at)),
    )
}

/// A profile that cannot be used is said once (nothing is scheduled then, and the calendar says
/// so); a record that cannot be read is said for its volume and does not hide the others.
pub fn lines(volumes: &VolumeList, history: &Path, profile: &Path, now: u64) -> Vec<String> {
    let Ok(profile) = load_profile(profile) else {
        return vec!["calendar unavailable profile".to_owned()];
    };
    volumes
        .sources()
        .map(|source| match read_of(history, source) {
            Ok(state) => line_of(source, &state.unwrap_or_default(), &profile, now),
            Err(_) => format!("calendar {source} state=unreadable"),
        })
        .collect()
}

/// What `Status` says of the maintenance of the repository, one line, from the **same** reading and the same
/// judgment as `Summary` (so that the panel cannot say what the bar does not), and a little more, because it
/// is behind polkit: a record that cannot be read is `unreadable` here and a failure there.
///
/// `maintenance state=<none|ok|interrupted|failed|stale|unreadable> at=<time|-> check=<ok|failed|-> restore=<ok|failed|->`
///
/// `at` is when the last round that left a word ended, and `check` and `restore` what it said; closed words
/// and a time, never a path or a text.
pub fn maintenance_line(files: &MaintenanceFiles, now: u64) -> String {
    let read = read_maintained(files.left);
    let state = match (&read, judge(&read, files.pinned, now)) {
        (Err(_), _) => "unreadable",
        (Ok(_), Maintenance::None) => "none",
        (Ok(_), Maintenance::Ok) => "ok",
        (Ok(_), Maintenance::Interrupted) => "interrupted",
        (Ok(_), Maintenance::Failed) => "failed",
        (Ok(_), Maintenance::Stale) => "stale",
    };
    let left = read.ok().flatten();
    format!(
        "maintenance state={state} at={} check={} restore={}",
        time(left.map(|l| l.at)),
        left.map_or("-", |l| l.check.word()),
        left.map_or("-", |l| l.restore.word()),
    )
}
