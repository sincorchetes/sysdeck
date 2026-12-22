//! What is worth telling the user, decided from the summary alone, which has **no name** to say. A
//! backup that fails, one that is late and a check of the repository that found the data bad (the
//! maintenance) are each told **at most once in a day** (`told`), whenever the
//! summary says so, also at the first reading after the service starts: a failure that nobody was
//! told of is not forgotten because the session began after it. A backup that ends well is told
//! only if the user chose it, and only when a run that was going is not any more and nothing is
//! wrong. A round of maintenance that was only **cut** (the disk or the destination went away) is a warning
//! of the bar and is not told: a cable that was pulled is not damage, and a disk that stays away is told by
//! the lateness of the copies. One reading tells at most four.

use sysdeck_core::{
    backup_notices::BackupNotices,
    backups::summary::{Health, Maintenance, Summary},
};

use crate::told::{Told, due};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// `sources` is how many fail; none when what fails is not a source (the list, the profile).
    Failing {
        sources: u32,
    },
    /// `hours` is how old the oldest good copy is, if there is one.
    Late {
        sources: u32,
        hours: Option<u64>,
    },
    /// A check or a restore test of the repository found the data bad: the copies may not be
    /// restorable. It says no more than that (there is no name to say which).
    Integrity,
    Finished,
}

#[derive(Default)]
pub struct Notices {
    was_running: bool,
}

impl Notices {
    /// What to tell now. `told` is changed for each notice of trouble that is told, and it is the
    /// caller's to keep.
    pub fn observe(
        &mut self,
        summary: &Summary,
        now: u64,
        choices: &BackupNotices,
        told: &mut Told,
    ) -> Vec<Notice> {
        let mut notices = Vec::new();
        if choices.trouble() {
            // An error that comes only from the maintenance (no source fails) is told as that and not as
            // a backup that fails with no number: it is its own notice, with its own day.
            let only_the_maintenance =
                summary.failing == 0 && summary.maintenance == Maintenance::Failed;
            if summary.health == Health::Error && !only_the_maintenance && due(told.failing, now) {
                told.failing = Some(now);
                notices.push(Notice::Failing {
                    sources: summary.failing,
                });
            }
            if summary.maintenance == Maintenance::Failed && due(told.integrity, now) {
                told.integrity = Some(now);
                notices.push(Notice::Integrity);
            }
            if summary.late > 0 && due(told.late, now) {
                told.late = Some(now);
                notices.push(Notice::Late {
                    sources: summary.late,
                    hours: summary.oldest_good_seconds.map(|seconds| seconds / 3600),
                });
            }
        }
        let ended_well = self.was_running && !summary.running && summary.health == Health::Ok;
        if choices.success() && ended_well {
            notices.push(Notice::Finished);
        }
        self.was_running = summary.running;
        notices
    }
}
