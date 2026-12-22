//! What `Summary` says: how the backups stand as a whole, from the **same** records, profile and
//! rules of lateness that `Status` and the calendar decide by (`sysdeck-backup-state`), so that the
//! bar cannot say what the panel does not. It is told to anybody and **names nothing**: the type of
//! `sysdeck-core` has numbers only, and this is the one place that fills it.

use std::path::Path;

use sysdeck_backup_snap::VolumeList;
use sysdeck_backup_state::{
    How, Late, Standing, late, load_profile, read_maintained, read_of, standing,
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

/// What the last round of maintenance left, from its record. **A round that was held back by a copy
/// (`later`) says nothing**: it learned nothing about the data, and the program does not even write it, but
/// a record that says it is read as no word. A record that cannot be read is a failure, like every other
/// thing that the health is decided by.
pub fn maintenance_of(record: &Path) -> Maintenance {
    match read_maintained(record) {
        Ok(None) => Maintenance::None,
        Ok(Some(left)) => match left.how {
            How::Well => Maintenance::Ok,
            How::Later => Maintenance::None,
            How::Attention => Maintenance::Failed,
            How::Interrupted => Maintenance::Interrupted,
        },
        Err(_) => Maintenance::Failed,
    }
}

/// The health that what the maintenance left asks for at least: a round that found the data bad is an
/// error whatever the sources say, and one that was cut is a warning.
fn asked_by(maintenance: Maintenance) -> Health {
    match maintenance {
        Maintenance::Failed => Health::Error,
        Maintenance::Interrupted => Health::Warn,
        Maintenance::None | Maintenance::Ok => Health::None,
    }
}

/// `running` is whether a run is going now, and `maintained` where the last round of maintenance left its
/// word. A profile that cannot be used is an error with nothing else to say (nothing is scheduled then); a
/// record that cannot be read counts as a source that fails.
pub fn summarize(
    volumes: &VolumeList,
    history: &Path,
    profile: &Path,
    maintained: &Path,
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
    summary.maintenance = maintenance_of(maintained);
    let Ok(profile) = load_profile(profile) else {
        summary.health = Health::Error;
        return summary;
    };
    for source in volumes.sources() {
        let Ok(state) = read_of(history, source) else {
            summary.failing += 1;
            continue;
        };
        let state = state.unwrap_or_default();
        match standing(&state) {
            Standing::Failing | Standing::PinError => summary.failing += 1,
            Standing::Offline => summary.offline += 1,
            Standing::New | Standing::Current | Standing::Busy => {}
        }
        if matches!(late(now, &state, &profile), Late::Yes { .. }) {
            summary.late += 1;
        }
        match state.ok {
            None => summary.never += 1,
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
