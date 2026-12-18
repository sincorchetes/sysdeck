//! What is worth telling the user, decided from the rows alone: a job of theirs that ended, a job
//! that failed, a printer that needs attention. **Each is told once**: a job by its id and uuid
//! when it passes from not ended to ended, a printer by its reason until it recovers. What was
//! there when the service started is not told, a cupsd that restarts tells nothing again, and one
//! read tells at most [`MOST_AT_ONCE`].

use std::collections::HashMap;

use sysdeck_core::printing_service::{Group, JobRow, PrinterRow};

/// The most notices one read makes, whatever ended in it.
pub const MOST_AT_ONCE: usize = 3;

#[derive(Debug, PartialEq, Eq)]
pub enum Notice {
    Finished {
        printer: String,
        title: String,
    },
    Failed {
        printer: String,
        title: String,
        reason: String,
    },
    NeedsAttention {
        printer: String,
        reason: String,
    },
}

#[derive(Default)]
pub struct Notices {
    /// Whether what is there now was seen before: false until the first read that worked.
    primed: bool,
    /// The jobs of the last read, and whether each had ended.
    seen: HashMap<(u32, String), bool>,
    /// The reason each printer was told for, until it recovers.
    reported: HashMap<String, String>,
}

impl Notices {
    pub fn observe(
        &mut self,
        jobs: &[JobRow],
        printers: &[PrinterRow],
        reachable: bool,
    ) -> Vec<Notice> {
        let mut notices = self.of_the_jobs(jobs);
        if reachable {
            notices.extend(self.of_the_printers(printers));
            self.primed = true;
        }
        notices.truncate(MOST_AT_ONCE);
        notices
    }

    fn of_the_jobs(&mut self, jobs: &[JobRow]) -> Vec<Notice> {
        let mut notices = Vec::new();
        let mut now = HashMap::new();
        for job in jobs {
            let ended = !matches!(Group::of(&job.4, &job.5), Group::Queued | Group::Printing);
            let key = (job.0, job.1.clone());
            let before = self.seen.get(&key).copied();
            now.insert(key, ended);
            if self.primed && ended && before != Some(true) {
                notices.extend(of_a_job(job));
            }
        }
        self.seen = now;
        notices
    }

    /// Only while cupsd answers: when it goes away nothing recovered, and nothing is forgotten.
    fn of_the_printers(&mut self, printers: &[PrinterRow]) -> Vec<Notice> {
        let mut notices = Vec::new();
        let mut now = HashMap::new();
        for printer in printers.iter().filter(|printer| !printer.4.is_empty()) {
            let told = self.reported.get(&printer.0) == Some(&printer.4);
            if self.primed && !told {
                notices.push(Notice::NeedsAttention {
                    printer: printer.0.clone(),
                    reason: printer.4.clone(),
                });
            }
            now.insert(printer.0.clone(), printer.4.clone());
        }
        self.reported = now;
        notices
    }
}

/// A job that the user cancelled is not told.
fn of_a_job(job: &JobRow) -> Option<Notice> {
    let (printer, title) = (job.2.clone(), job.3.clone());
    match Group::of(&job.4, &job.5) {
        Group::Completed if job.4 == "completed" => Some(Notice::Finished { printer, title }),
        Group::Error => Some(Notice::Failed {
            printer,
            title,
            reason: job.5.clone(),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
