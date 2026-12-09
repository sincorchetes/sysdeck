//! Where the records come from: the audit transport of the journal.
//!
//! The documented exception of the Logs panel: read only, unprivileged, with `sdjournal`, no process
//! spawned. The read is bounded in entries, in time and in what it keeps, so a big journal (or a
//! machine whose rules record every system call) cannot hold the job.

use std::time::{Duration, Instant};

use sdjournal::{Journal, SdJournalError};
use sysdeck_core::security::fields::clean;

use crate::record::{Record, parse};

/// Most records kept.
pub const MOST: usize = 300;
/// Most entries one reading looks at, and the longest it takes.
const LOOKS: usize = 60_000;
const TIME: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The user may not read the journal.
    Unreadable,
    Other(String),
}

/// Where the records come from, so the tests need no journal.
pub trait Source: Send + Sync + 'static {
    /// The newest records, newest first.
    fn newest(&self) -> Result<Vec<Record>, Trouble>;
}

/// The journal of this machine.
pub struct Disk;

impl Source for Disk {
    fn newest(&self) -> Result<Vec<Record>, Trouble> {
        let journal = Journal::open_default().map_err(trouble)?;
        let mut query = journal.query();
        query.reverse(true).match_exact("_TRANSPORT", b"audit");
        let started = Instant::now();
        let mut records = Vec::new();
        for (looked, item) in query.iter().map_err(trouble)?.enumerate() {
            let entry = item.map_err(trouble)?;
            if let Some(message) = entry.get("MESSAGE")
                && let Some(record) =
                    parse(entry.realtime_usec(), &String::from_utf8_lossy(message))
            {
                records.push(record);
            }
            if records.len() >= MOST || looked >= LOOKS || started.elapsed() > TIME {
                break;
            }
        }
        Ok(records)
    }
}

fn trouble(error: SdJournalError) -> Trouble {
    match error {
        SdJournalError::PermissionDenied { .. } | SdJournalError::NotFound => Trouble::Unreadable,
        other => Trouble::Other(clean(&other.to_string(), 200)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run by hand (`cargo test -- --ignored --nocapture`) on a machine with the journal.
    #[test]
    #[ignore = "reads the journal of this machine"]
    fn the_real_machine_reads() {
        match Disk.newest() {
            Ok(records) => {
                println!("{} records", records.len());
                let mut kinds: Vec<&str> = records.iter().map(|r| r.kind.as_str()).collect();
                kinds.sort_unstable();
                kinds.dedup();
                println!("{kinds:?}");
                records.iter().take(3).for_each(|r| println!("{r:?}"));
                assert!(records.len() <= MOST);
            }
            Err(trouble) => println!("{trouble:?}"),
        }
    }
}
