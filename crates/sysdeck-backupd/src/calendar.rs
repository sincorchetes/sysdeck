//! What `Status` says of the calendar: one line for each volume of the list, from the records that
//! the runs and the calendar leave, with the **same** `due` and `late` that `sysdeck-backup-schedule`
//! decides by, so that what is shown is what will be done.
//!
//! `calendar <vg>/<lv> state=<word> late=<no|seconds> ok=<time|-> failed=<time|-> last=<time|-> next=<now|seconds>`
//!
//! `state` is how the **last attempt** ended (`new`, `current`, `offline`, `busy`, `failing`,
//! `pin-error`): a disk that is away is `offline` and a repository that is not the pinned one is
//! `pin-error`, never the same word. `late` is apart, for how many seconds the last good copy is
//! past its age. `next` is how long until a copy is due again.

use std::path::Path;

use sysdeck_backup_snap::{LvmName, VolumeList};
use sysdeck_backup_state::{
    Due, Late, Profile, VolumeState, due, late, load_profile, read, standing,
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
    let late = match late(now, state, profile) {
        Late::No => "no".to_owned(),
        Late::Yes { for_seconds } => for_seconds.to_string(),
    };
    let next = match due(now, state, profile) {
        Due::Yes => "now".to_owned(),
        Due::NotYet { in_seconds } => in_seconds.to_string(),
    };
    format!(
        "calendar {vg}/{lv} state={} late={late} ok={} failed={} last={} next={next}",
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
        .iter()
        .map(|(vg, lv)| match read(history, vg, lv) {
            Ok(state) => line(vg, lv, &state.unwrap_or_default(), &profile, now),
            Err(_) => format!("calendar {vg}/{lv} state=unreadable"),
        })
        .collect()
}
