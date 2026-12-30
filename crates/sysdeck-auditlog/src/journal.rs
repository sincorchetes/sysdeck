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
pub const UNITS: [&str; 14] = [
    "sysdeck-backupd.service",
    "sysdeck-fand.service",
    "sysdeck-gpud.service",
    "sysdeck-groupd.service",
    "sysdeck-logindd.service",
    "sysdeck-netd.service",
    "sysdeck-powerd.service",
    "sysdeck-priorityd.service",
    "sysdeck-repod.service",
    "sysdeck-selinuxd.service",
    "sysdeck-signalsd.service",
    "sysdeck-sysctld.service",
    "sysdeck-ufwd.service",
    "sysdeck-zfsd.service",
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
        refused: is_refused(&message),
        message,
    })
}

/// The shape `sysdeck_audit` writes: `uid 1000 asked "..." for pid 7 (comm): done`, or without the
/// process when the request is not about one: `uid 1000 asked "...": done`.
pub fn is_request(message: &str) -> bool {
    message.starts_with("uid ") && message.contains(" asked ")
}

/// Whether the request was refused. What it asked is in quotes (and may say anything), so it is
/// looked for after them: the rest is ` for pid 7 (comm): refused…` or `: refused…`. The name of
/// the process is its owner's to choose, and `sysdeck_audit` writes it with no parenthesis in it,
/// so the outcome is what follows the first `)`.
pub fn is_refused(message: &str) -> bool {
    let Some(start) = message.find(" asked \"").map(|at| at + " asked \"".len()) else {
        return false;
    };
    let mut escaped = false;
    let end = message[start..].char_indices().find(|(_, c)| {
        let closes = !escaped && *c == '"';
        escaped = !escaped && *c == '\\';
        closes
    });
    let Some((at, _)) = end else {
        return false;
    };
    let rest = &message[start + at + 1..];
    let outcome = match rest.strip_prefix(" for pid ") {
        Some(process) => process.find(')').map_or("", |close| &process[close + 1..]),
        None => rest,
    };
    outcome.starts_with(": refused")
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
        assert!(is_request("uid 1000 asked \"set\" for pid 7 (x): done"));
        assert!(is_request("uid 1000 asked \"set\": done"));
        assert!(!is_request("Started sysdeck service."));
        assert!(!is_request("asked uid 1"));
        assert!(!is_request("uid 1000 said hello"));
    }
    #[test]
    fn a_request_is_refused_by_what_follows_what_it_asked_in_either_shape() {
        assert!(is_refused("uid 1 asked \"set\" for pid 7 (x): refused: no"));
        assert!(is_refused("uid 1 asked \"set\": refused: no"));
        assert!(!is_refused("uid 1 asked \"set\" for pid 7 (x): done"));
        assert!(!is_refused("uid 1 asked \"set\": done"));
    }

    #[test]
    fn what_was_asked_cannot_make_a_done_request_look_refused_or_the_other_way() {
        assert!(!is_refused("uid 1 asked \"a\\\": refused\": done"));
        assert!(!is_refused("uid 1 asked \"x): refused\": done"));
        assert!(is_refused("uid 1 asked \"q\\\"\": refused: no"));
        assert!(!is_refused("uid 1 asked \"never closed: refused"));
        assert!(!is_refused("not a request: refused"));
    }

    #[test]
    fn the_name_of_the_process_cannot_make_a_done_request_look_refused() {
        // What `sysdeck_audit` writes for a process called `x): refused`: no parenthesis.
        assert!(!is_refused(
            "uid 1 asked \"nice\" for pid 7 (x?: refused): done"
        ));
        assert!(is_refused(
            "uid 1 asked \"nice\" for pid 7 (x?: done): refused: no"
        ));
        assert!(!is_refused(
            "uid 1 asked \"nice\" for pid 7 (never closed: refused"
        ));
    }

    #[test]
    fn every_service_that_writes_its_requests_down_is_read() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut writers = Vec::new();
        for entry in std::fs::read_dir(&crates).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            let main = crates.join(&name).join("src/main.rs");
            let writes = std::fs::read_to_string(&main)
                .is_ok_and(|text| text.contains("WriterJournal::stderr()"));
            if writes {
                writers.push(format!("{name}.service"));
            }
        }
        writers.sort_unstable();
        assert!(!writers.is_empty());
        assert_eq!(
            writers, UNITS,
            "the services that write requests are the units read"
        );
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
