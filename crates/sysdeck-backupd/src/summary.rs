//! What `Summary` says: how the backups stand as a whole, from the **same** records, profile and
//! rules of lateness that `Status` and the calendar decide by (`sysdeck-backup-state`), so that the
//! bar cannot say what the panel does not. It is told to anybody and **names nothing**: the type of
//! `sysdeck-core` has numbers only, and this is the one place that fills it.

use std::{fs, path::Path, time::UNIX_EPOCH};

use sysdeck_backup_snap::VolumeList;
use sysdeck_backup_state::{
    How, Late, Maintained, Standing, StateError, late, load_profile, read_maintained, read_of,
    reference, stale, standing,
};
use sysdeck_core::backups::summary::{Health, MOST_SOURCES, Maintenance, Summary};

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(MOST_SOURCES)
}

/// What is said when what the calendar is decided by cannot be read: the list of root's, which
/// nothing can be said without.
pub fn unreadable(running: bool) -> Summary {
    Summary {
        health: Health::Error,
        running,
        ..Summary::default()
    }
}

/// Where the word of the maintenance is (what the last round left) and the reference of its age when no
/// round ever ran (the pin of the repository, of which only the time is read).
#[derive(Debug, Clone, Copy)]
pub struct MaintenanceFiles<'a> {
    pub left: &'a Path,
    pub pinned: &'a Path,
}

/// When the repository was pinned, in seconds, from the time of the file: a link, a folder or what cannot be
/// looked at is no time, and the content is never read.
fn pinned_at(pinned: &Path) -> Option<u64> {
    let meta = fs::symlink_metadata(pinned).ok().filter(|m| m.is_file())?;
    let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(since.as_secs())
}

/// What the maintenance is, from what the last round left and how long ago that was. **A round that was held
/// back by a copy (`later`) says nothing**: it learned nothing about the data, and the program does not even
/// write it, but a record that says it is read as no word. A record that cannot be read is a failure, like
/// every other thing that the health is decided by. A round that went well, or none at all, is **stale** when
/// two weeks have gone without a round that ran (counted from the one that did, or from the pin of the
/// repository if none ever did, or not at all when there is no pin): the one that failed or was cut stays as
/// it was, which is already worse.
pub fn maintenance_of(files: &MaintenanceFiles, now: u64) -> Maintenance {
    judge(&read_maintained(files.left), files.pinned, now)
}

/// The same from a record that was already read, so that a line that says more of it (`Status`) and the
/// summary cannot read it twice and disagree.
pub fn judge(
    read: &Result<Option<Maintained>, StateError>,
    pinned: &Path,
    now: u64,
) -> Maintenance {
    let (word, left_at) = match read {
        Ok(None) => (Maintenance::None, None),
        Ok(Some(left)) => match left.how {
            How::Well => (Maintenance::Ok, Some(left.at)),
            How::Later => (Maintenance::None, None),
            How::Attention => return Maintenance::Failed,
            How::Interrupted => return Maintenance::Interrupted,
        },
        Err(_) => return Maintenance::Failed,
    };
    let stopped = reference(left_at, pinned_at(pinned)).is_some_and(|since| stale(now, since));
    if stopped { Maintenance::Stale } else { word }
}

/// The health that what the maintenance left asks for at least: a round that found the data bad is an
/// error whatever the sources say, and one that was cut is a warning.
fn asked_by(maintenance: Maintenance) -> Health {
    match maintenance {
        Maintenance::Failed => Health::Error,
        Maintenance::Interrupted | Maintenance::Stale => Health::Warn,
        Maintenance::None | Maintenance::Ok => Health::None,
    }
}

/// `running` is whether a run is going now, and `maintenance` where the last round of maintenance left its
/// word and how old it can be. A profile that cannot be used is an error with nothing else to say (nothing is scheduled then); a
/// record that cannot be read counts as a source that fails.
pub fn summarize(
    volumes: &VolumeList,
    history: &Path,
    profile: &Path,
    maintenance: &MaintenanceFiles,
    now: u64,
    running: bool,
) -> Summary {
    let mut summary = Summary {
        running,
        sources: count(volumes.len()),
        ..Summary::default()
    };
    if volumes.is_empty() {
        return summary;
    }
    summary.maintenance = maintenance_of(maintenance, now);
    let Ok(profile) = load_profile(profile) else {
        summary.health = Health::Error;
        return summary;
    };
    for source in volumes.sources() {
        let Ok(state) = read_of(history, source) else {
            summary.failing = summary.failing.saturating_add(1);
            continue;
        };
        let state = state.unwrap_or_default();
        match standing(&state) {
            Standing::Failing | Standing::PinError => {
                summary.failing = summary.failing.saturating_add(1)
            }
            Standing::Offline => summary.offline = summary.offline.saturating_add(1),
            Standing::New | Standing::Current | Standing::Busy => {}
        }
        if matches!(late(now, &state, &profile), Late::Yes { .. }) {
            summary.late = summary.late.saturating_add(1);
        }
        match state.ok {
            None => summary.never = summary.never.saturating_add(1),
            Some(at) => {
                let age = now.saturating_sub(at);
                summary.oldest_good_seconds = summary.oldest_good_seconds.max(Some(age));
            }
        }
    }
    let of_the_sources = if summary.failing > 0 {
        Health::Error
    } else if summary.late > 0 || summary.offline > 0 {
        Health::Warn
    } else {
        Health::Ok
    };
    summary.health = of_the_sources.max(asked_by(summary.maintenance));
    summary
}
