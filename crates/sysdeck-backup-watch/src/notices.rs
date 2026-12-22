//! What is worth telling the user, decided from the summary alone, which has **no name** to say. A
//! backup that fails and one that is late are each told **at most once in a day** (`told`), whenever the
//! summary says so, also at the first reading after the service starts: a failure that nobody was
//! told of is not forgotten because the session began after it. A backup that ends well is told
//! only if the user chose it, and only when a run that was going is not any more and nothing is
//! wrong. One reading tells at most three.

use sysdeck_core::{
    backup_notices::BackupNotices,
    backups::summary::{Health, Summary},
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
            if summary.health == Health::Error && due(told.failing, now) {
                told.failing = Some(now);
                notices.push(Notice::Failing {
                    sources: summary.failing,
                });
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
