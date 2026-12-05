//! Reading the journal.
//!
//! **A documented exception to "everything goes through D-Bus and systemd"** (see AGENTS.md): the
//! journal has no D-Bus API, so its files are read directly, read-only, from the unprivileged TUI,
//! with `sdjournal` (pure Rust, no `libsystemd`, no `journalctl`, no process spawned, no `unsafe`
//! of ours). The user sees only what the system lets their user read: the files of `systemd-journal`
//! are readable by that group and, through the ACLs systemd sets, by `adm` and `wheel`, and a user
//! always reads their own journal.
//!
//! The files are untrusted (any program of any user can log anything): `sdjournal` parses with
//! bounds, and everything taken from an entry is cleaned and cut (see `model`). A search is bounded
//! in entries and in time, so a big journal cannot hold the job.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use sdjournal::{EntryRef, Journal, JournalConfig, SdJournalError};

use crate::export;
use crate::model::{
    Entry, Filter, MAX_FIELDS, MAX_MESSAGE, MAX_NAME, MAX_VALUE, Page, Position, Priority, Trouble,
    clean,
};

/// Most entries in a page.
pub const PAGE: usize = 400;
/// Most entries a search looks at, and the longest it takes, before it says where it got to.
const SEARCH_LOOKS: usize = 60_000;
const SEARCH_TIME: Duration = Duration::from_millis(1500);

/// Most lines, and most bytes, an export holds, and the longest it takes.
const EXPORT_LINES: usize = 100_000;
const EXPORT_BYTES: usize = 32 * 1024 * 1024;
const EXPORT_TIME: Duration = Duration::from_secs(60);

/// What an export comes to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lines {
    pub lines: Vec<String>,
    /// A bound was reached: older entries that pass were left out.
    pub cut: bool,
}

mod page;
mod query;

use page::{collect, has_text, units_of};
use query::{UNIT_FIELDS, floor, query};

/// Most terms a query holds.
const QUERY_TERMS: usize = 128;

/// Where the entries come from, so the tests of the panel and the job need no journal.
pub trait Source: Send + Sync {
    /// The newest entries that pass the filter, oldest first. `now` is in microseconds.
    fn newest(&self, filter: &Filter, now: u64) -> Result<Page, Trouble>;
    /// The entries just older than `before`.
    fn older(&self, filter: &Filter, before: &Position, now: u64) -> Result<Page, Trouble>;
    /// The entries written after `after`, oldest first.
    fn after(&self, filter: &Filter, after: &Position) -> Result<Vec<Entry>, Trouble>;
    /// Everything that passes the filter, as lines, oldest first, within the bounds of an export.
    fn lines(&self, filter: &Filter, now: u64) -> Result<Lines, Trouble>;
    /// The units that wrote under the boot, the priority and the time of the filter, by name.
    fn units(&self, filter: &Filter, now: u64) -> Result<Vec<String>, Trouble>;
}

/// The journal files of the machine, or of a folder.
pub struct Disk {
    /// How many entries a search looks at before it says where it got to.
    search_looks: usize,
    dir: Option<PathBuf>,
}

impl Disk {
    /// The journal of the machine and of the user.
    pub fn system() -> Self {
        Self {
            search_looks: SEARCH_LOOKS,
            dir: None,
        }
    }

    /// The journal files of one folder, for the tests.
    #[cfg(test)]
    pub fn in_dir(dir: PathBuf) -> Self {
        Self {
            search_looks: SEARCH_LOOKS,
            dir: Some(dir),
        }
    }

    /// A search that gives up after `looks` entries, for the tests of the bound.
    #[cfg(test)]
    pub fn with_search_looks(mut self, looks: usize) -> Self {
        self.search_looks = looks;
        self
    }

    fn open(&self) -> Result<Journal, Trouble> {
        // A unit under every priority is one branch for each priority and field, which is more
        // terms than the library takes unless told.
        let config = JournalConfig {
            max_query_terms: QUERY_TERMS,
            ..JournalConfig::default()
        };
        let opened = match &self.dir {
            None => Journal::open_default_with_config(config),
            Some(dir) => Journal::open_dir_with_config(dir, config),
        };
        opened.map_err(trouble)
    }
}

fn trouble(error: SdJournalError) -> Trouble {
    match error {
        SdJournalError::PermissionDenied { .. } | SdJournalError::NotFound => Trouble::Unreadable,
        other => Trouble::Other(clean(other.to_string().as_bytes(), 200)),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The entry for what the journal has, with everything cleaned and cut.
fn entry_of(raw: &EntryRef) -> Option<Entry> {
    let text = |field: &str, most: usize| raw.get(field).map(|v| clean(v, most));
    let source = text("_SYSTEMD_UNIT", MAX_NAME)
        .or_else(|| text("_SYSTEMD_USER_UNIT", MAX_NAME))
        .or_else(|| text("SYSLOG_IDENTIFIER", MAX_NAME))
        .or_else(|| text("_COMM", MAX_NAME))
        .unwrap_or_default();
    let time = raw.realtime_usec();
    Some(Entry {
        position: Position {
            time,
            cursor: raw.cursor().ok()?.to_string(),
        },
        time,
        priority: Priority::of(raw.get("PRIORITY")),
        source,
        pid: raw
            .get("_PID")
            .and_then(|p| std::str::from_utf8(p).ok())
            .and_then(|p| p.parse().ok()),
        message: text("MESSAGE", MAX_MESSAGE).unwrap_or_default(),
        boot: hex(&raw.boot_id()),
        fields: raw
            .iter_fields()
            .take(MAX_FIELDS)
            .map(|(name, value)| (clean(name.as_bytes(), MAX_NAME), clean(value, MAX_VALUE)))
            .collect(),
    })
}

impl Source for Disk {
    fn newest(&self, filter: &Filter, now: u64) -> Result<Page, Trouble> {
        let journal = self.open()?;
        collect(
            query(&journal, filter),
            filter,
            None,
            floor(filter, now),
            self.search_looks,
        )
    }

    fn older(&self, filter: &Filter, before: &Position, now: u64) -> Result<Page, Trouble> {
        let journal = self.open()?;
        let mut q = query(&journal, filter);
        q.until_realtime(
            filter
                .range
                .until
                .map_or(before.time, |u| u.min(before.time)),
        );
        collect(
            q,
            filter,
            Some(before),
            floor(filter, now),
            self.search_looks,
        )
    }

    fn lines(&self, filter: &Filter, now: u64) -> Result<Lines, Trouble> {
        let journal = self.open()?;
        let needle = filter.text.as_ref().map(|t| t.to_lowercase());
        let started = Instant::now();
        let (mut out, mut bytes) = (Lines::default(), 0_usize);
        let oldest = floor(filter, now);
        for item in query(&journal, filter).iter().map_err(trouble)? {
            let raw = item.map_err(trouble)?;
            if raw.realtime_usec() < oldest {
                break;
            }
            let full = out.lines.len() >= EXPORT_LINES || bytes >= EXPORT_BYTES;
            if full || started.elapsed() > EXPORT_TIME {
                out.cut = true;
                break;
            }
            if needle.as_ref().is_none_or(|n| has_text(&raw, n))
                && let Some(entry) = entry_of(&raw)
            {
                let line = export::line(&entry);
                bytes += line.len();
                out.lines.push(line);
            }
        }
        out.lines.reverse();
        Ok(out)
    }

    fn units(&self, filter: &Filter, now: u64) -> Result<Vec<String>, Trouble> {
        let journal = self.open()?;
        let wide = Filter {
            unit: None,
            text: None,
            ..filter.clone()
        };
        units_of(query(&journal, &wide), floor(&wide, now), self.search_looks)
    }

    fn after(&self, filter: &Filter, after: &Position) -> Result<Vec<Entry>, Trouble> {
        let journal = self.open()?;
        let cursor = sdjournal::Cursor::parse(&after.cursor).map_err(trouble)?;
        let mut q = query(&journal, filter);
        // Going forward from the cursor, oldest first.
        q.reverse(false).after_cursor(cursor).limit(PAGE);
        let needle = filter.text.as_ref().map(|t| t.to_lowercase());
        let mut entries = Vec::new();
        for item in q.iter().map_err(trouble)? {
            let raw = item.map_err(trouble)?;
            if needle.as_ref().is_none_or(|n| has_text(&raw, n))
                && let Some(entry) = entry_of(&raw)
            {
                entries.push(entry);
            }
        }
        Ok(entries)
    }
}

#[cfg(test)]
mod tests;
