//! What the service knows: the printers and the jobs of the user as the last read of cupsd left
//! them, bounded, plus the last jobs it saw end, which cupsd may forget. Nothing here names a
//! document beyond the title, and nothing is written anywhere.

use std::collections::VecDeque;

use sysdeck_core::printing_service::{
    Group, JobRow, MOST_JOBS, MOST_PRINTERS, PrinterDetail, PrinterRow, Status,
};

/// The jobs that ended and are kept after cupsd forgets them.
pub const MOST_REMEMBERED: usize = 50;
/// How long a failed job still counts for the icon.
pub const RECENT_SECONDS: u64 = 86_400;

/// One read of cupsd that worked.
#[derive(Default)]
pub struct Reading {
    pub printers: Vec<PrinterRow>,
    /// The same printers, in the same order, with what the panel shows and pins of them.
    pub details: Vec<PrinterDetail>,
    pub jobs: Vec<JobRow>,
}

/// What a read changed, so that only what changed is told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub jobs: bool,
    pub printers: bool,
}

#[derive(Default)]
pub struct State {
    reachable: bool,
    printers: Vec<PrinterRow>,
    details: Vec<PrinterDetail>,
    jobs: Vec<JobRow>,
    remembered: VecDeque<JobRow>,
}

impl State {
    /// Takes a read, or `None` if cupsd did not answer.
    pub fn apply(&mut self, reading: Option<Reading>) -> Change {
        let (was_reachable, before) = (self.reachable, self.list_jobs());
        let before_printers = (
            std::mem::take(&mut self.printers),
            std::mem::take(&mut self.details),
        );
        self.reachable = reading.is_some();
        if let Some(mut reading) = reading {
            reading.printers.truncate(MOST_PRINTERS);
            reading.details.truncate(MOST_PRINTERS);
            reading.printers.sort_by_key(|printer| !printer.3);
            reading.details.sort_by_key(|printer| !printer.3);
            // cupsd lists the oldest first: the newest are the ones to keep.
            reading.jobs.sort_by_key(newest_first);
            reading.jobs.truncate(MOST_JOBS);
            self.remember_the_ended(&reading.jobs);
            self.printers = reading.printers;
            self.details = reading.details;
            self.jobs = reading.jobs;
        } else {
            self.jobs.clear();
        }
        Change {
            jobs: self.list_jobs() != before,
            printers: self.reachable != was_reachable
                || (self.printers.clone(), self.details.clone()) != before_printers,
        }
    }

    fn remember_the_ended(&mut self, jobs: &[JobRow]) {
        for job in jobs.iter().filter(|job| ended(job)) {
            if !self.remembered.iter().any(|kept| same(kept, job)) {
                self.remembered.push_front(job.clone());
            }
        }
        self.remembered.truncate(MOST_REMEMBERED);
    }

    pub fn list_printer_details(&self) -> Vec<PrinterDetail> {
        self.details.clone()
    }

    pub fn list_printers(&self) -> Vec<PrinterRow> {
        self.printers.clone()
    }

    /// The jobs cupsd holds and those it forgot, newest first.
    pub fn list_jobs(&self) -> Vec<JobRow> {
        let mut jobs = self.jobs.clone();
        for kept in &self.remembered {
            if !jobs.iter().any(|job| same(job, kept)) {
                jobs.push(kept.clone());
            }
        }
        jobs.sort_by_key(newest_first);
        jobs.truncate(MOST_JOBS);
        jobs
    }

    /// Whether a job of the user is waiting or printing, which is when it is worth asking often.
    pub fn is_busy(&self) -> bool {
        self.jobs.iter().any(|job| !ended(job))
    }

    pub fn status(&self, now: u64) -> Status {
        let jobs = self.list_jobs();
        let count = |wanted: Group| {
            let found = jobs.iter().filter(|job| group(job) == wanted);
            u32::try_from(found.count()).unwrap_or(u32::MAX)
        };
        let failed = jobs
            .iter()
            .filter(|job| group(job) == Group::Error && recent(job, now))
            .count();
        (
            self.reachable,
            u32::try_from(self.printers.len()).unwrap_or(u32::MAX),
            count(Group::Queued),
            count(Group::Printing),
            u32::try_from(failed).unwrap_or(u32::MAX),
            self.printers.iter().any(|printer| !printer.4.is_empty()),
        )
    }
}

fn newest_first(job: &JobRow) -> std::cmp::Reverse<(u64, u32)> {
    std::cmp::Reverse((job.7, job.0))
}

fn group(job: &JobRow) -> Group {
    Group::of(&job.4, &job.5)
}

fn ended(job: &JobRow) -> bool {
    !matches!(group(job), Group::Queued | Group::Printing)
}

/// The same job: an id can come back after cupsd restarts, its uuid does not.
fn same(left: &JobRow, right: &JobRow) -> bool {
    left.0 == right.0 && left.1 == right.1
}

fn recent(job: &JobRow, now: u64) -> bool {
    let ended_at = if job.8 == 0 { job.7 } else { job.8 };
    now.saturating_sub(ended_at) <= RECENT_SECONDS
}

#[cfg(test)]
mod tests;
