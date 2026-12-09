//! Where the status and the events come from.
//!
//! The events are read from the journal, the documented exception of the Logs panel: read only,
//! unprivileged, with `sdjournal`, no process spawned. The kernel's audit lines and those of
//! `auditd` are there for whoever may read the journal. The read is bounded in entries, in time and
//! in what it keeps, so a big journal cannot hold the job.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use sdjournal::{Journal, SdJournalError};
use sysdeck_core::security::mac::{self, Boolean, Status};

use sysdeck_core::security::fields::clean;

use crate::event::{Event, parse, repeats};

/// Most events kept.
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

/// Where the readings come from, so the tests need no machine.
pub trait Source: Send + Sync + 'static {
    fn status(&self) -> Status;
    /// The newest events, newest first.
    fn events(&self) -> Result<Vec<Event>, Trouble>;
    /// The booleans of the SELinux policy, by name.
    fn booleans(&self) -> Vec<Boolean>;
}

/// This machine.
pub struct Disk;

impl Source for Disk {
    fn status(&self) -> Status {
        mac::status(Path::new("/"))
    }

    fn booleans(&self) -> Vec<Boolean> {
        mac::booleans(Path::new("/"))
    }

    fn events(&self) -> Result<Vec<Event>, Trouble> {
        let journal = Journal::open_default().map_err(trouble)?;
        let mut query = journal.query();
        query.reverse(true);
        for transport in ["kernel", "audit"] {
            query.or_group(|group| {
                group.match_exact("_TRANSPORT", transport.as_bytes());
            });
        }
        let started = Instant::now();
        let mut events = Vec::new();
        for (looked, item) in query.iter().map_err(trouble)?.enumerate() {
            let entry = item.map_err(trouble)?;
            if let Some(message) = entry.get("MESSAGE")
                && let Some(event) = parse(entry.realtime_usec(), &String::from_utf8_lossy(message))
                && !events.last().is_some_and(|kept| repeats(kept, &event))
            {
                events.push(event);
            }
            if events.len() >= MOST || looked >= LOOKS || started.elapsed() > TIME {
                break;
            }
        }
        Ok(events)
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
        let status = Disk.status();
        println!("{status:?}");
        match Disk.events() {
            Ok(events) => {
                println!("{} events", events.len());
                events.iter().take(3).for_each(|e| println!("{e:?}"));
                assert!(events.len() <= MOST);
            }
            Err(trouble) => println!("{trouble:?}"),
        }
    }
}
