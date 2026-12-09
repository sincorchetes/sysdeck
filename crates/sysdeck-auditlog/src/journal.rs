//! Reading the requests the services of sysdeck wrote down.
//!
//! The files are untrusted: `sdjournal` parses with bounds, the unit is a field the journal itself
//! sets (a program cannot choose it), and the text is cleaned and cut before it is kept. The read
//! is bounded in entries, in time and in what it keeps, so a big journal cannot hold the job.

use std::time::{Duration, Instant};

use sdjournal::{EntryRef, Journal, SdJournalError};

/// Most records kept.
pub const MOST: usize = 300;
/// Most entries one reading looks at, and the longest it takes.
const LOOKS: usize = 50_000;
const TIME: Duration = Duration::from_millis(1500);
/// Most characters of one message.
const MOST_TEXT: usize = 300;

/// The units that write what they were asked down (`sysdeck_audit::note_request`).
pub const UNITS: [&str; 11] = [
    "sysdeck-fand.service",
    "sysdeck-gpud.service",
    "sysdeck-groupd.service",
    "sysdeck-logindd.service",
    "sysdeck-netd.service",
    "sysdeck-powerd.service",
    "sysdeck-priorityd.service",
    "sysdeck-repod.service",
    "sysdeck-signalsd.service",
    "sysdeck-sysctld.service",
    "sysdeck-ufwd.service",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Microseconds since the epoch.
    pub time: u64,
    /// The service that wrote it, without `.service`.
    pub unit: String,
    pub message: String,
    /// The request was refused.
    pub refused: bool,
}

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

/// The journal files of the machine.
pub struct Disk;

impl Source for Disk {
    fn newest(&self) -> Result<Vec<Record>, Trouble> {
        let journal = Journal::open_default().map_err(trouble)?;
        let mut query = journal.query();
        query.reverse(true);
        for unit in UNITS {
            query.or_group(|group| {
                group.match_exact("_SYSTEMD_UNIT", unit.as_bytes());
            });
        }
        let started = Instant::now();
        let mut records = Vec::new();
        for (looked, item) in query.iter().map_err(trouble)?.enumerate() {
            if let Some(record) = record_of(&item.map_err(trouble)?) {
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
        other => Trouble::Other(clean(other.to_string().as_bytes())),
    }
}

/// The record for an entry that is a request, or nothing for the rest of what a service says.
fn record_of(raw: &EntryRef) -> Option<Record> {
    let message = clean(raw.get("MESSAGE")?);
    if !is_request(&message) {
        return None;
    }
    let unit = clean(raw.get("_SYSTEMD_UNIT")?);
    Some(Record {
        time: raw.realtime_usec(),
        unit: unit.trim_end_matches(".service").to_owned(),
        refused: message.contains("): refused"),
        message,
    })
}

/// The shape `sysdeck_audit` writes: `uid 1000 asked "..." for pid 0 (comm): done`.
pub fn is_request(message: &str) -> bool {
    message.starts_with("uid ") && message.contains(" asked ")
}

/// Text from the journal, safe to draw: control characters (escape sequences among them)
/// replaced, and cut.
pub fn clean(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(MOST_TEXT)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_lines_of_a_request_count() {
        assert!(is_request("uid 1000 asked \"set\" for pid 0 (x): done"));
        assert!(!is_request("Started sysdeck service."));
        assert!(!is_request("asked uid 1"));
    }

    #[test]
    fn text_is_cleaned_and_cut() {
        assert_eq!(clean(b"a\x1b[2Jb"), "a?[2Jb");
        assert_eq!(clean(&[b'x'; 1000]).len(), MOST_TEXT);
        assert_eq!(clean(&[0xff, b'a']), "\u{fffd}a");
    }

    #[test]
    fn every_unit_is_a_sysdeck_service() {
        assert!(
            UNITS
                .iter()
                .all(|u| u.starts_with("sysdeck-") && u.ends_with("d.service"))
        );
        let mut sorted = UNITS;
        sorted.sort_unstable();
        assert_eq!(
            sorted, UNITS,
            "kept in order, so a duplicate is easy to see"
        );
    }
}
