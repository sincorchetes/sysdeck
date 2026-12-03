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

use sdjournal::{EntryRef, Journal, JournalQuery, SdJournalError};

use crate::model::{
    Boot, Entry, Filter, MAX_FIELDS, MAX_MESSAGE, MAX_NAME, MAX_VALUE, Page, Position, Priority,
    Trouble, clean,
};

/// Most entries in a page.
pub const PAGE: usize = 400;
/// Most entries a search looks at, and the longest it takes, before it says where it got to.
const SEARCH_LOOKS: usize = 60_000;
const SEARCH_TIME: Duration = Duration::from_millis(1500);

/// Where the entries come from, so the tests of the panel and the job need no journal.
pub trait Source: Send + Sync {
    /// The newest entries that pass the filter, oldest first. `now` is in microseconds.
    fn newest(&self, filter: &Filter, now: u64) -> Result<Page, Trouble>;
    /// The entries just older than `before`.
    fn older(&self, filter: &Filter, before: &Position, now: u64) -> Result<Page, Trouble>;
    /// The entries written after `after`, oldest first.
    fn after(&self, filter: &Filter, after: &Position) -> Result<Vec<Entry>, Trouble>;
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
        let opened = match &self.dir {
            None => Journal::open_default(),
            Some(dir) => Journal::open_dir(dir),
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

/// The boot that is running: the one of the newest entry of the journal.
fn current_boot(journal: &Journal) -> Option<String> {
    let mut q = journal.query();
    q.reverse(true).limit(1);
    let newest = q.iter().ok()?.next()?.ok()?;
    Some(hex(&newest.boot_id()))
}

/// The query for a filter, newest first. Every term is a field the journal itself keeps, so it is
/// answered from its indexes.
fn query(journal: &Journal, filter: &Filter, now: u64) -> JournalQuery {
    let mut q = journal.query();
    q.reverse(true);
    if let (Boot::Current, Some(boot)) = (filter.boot, current_boot(journal)) {
        q.match_exact("_BOOT_ID", boot.as_bytes());
    }
    // One branch for each priority that passes: the branches are OR-ed, the rest is AND-ed.
    if let Some(range) = filter.level.priorities() {
        for priority in range {
            q.or_group(|g| {
                g.match_exact("PRIORITY", priority.to_string().as_bytes());
            });
        }
    }
    if let Some(unit) = &filter.unit {
        q.match_unit(unit);
    }
    if let Some(seconds) = filter.window.seconds() {
        q.since_realtime(now.saturating_sub(seconds.saturating_mul(1_000_000)));
    }
    q
}

/// Most units a list holds.
const MOST_UNITS: usize = 1000;

/// The units seen in the newest entries, as far as a search may look.
fn units_of(q: &JournalQuery, search_looks: usize) -> Result<Vec<String>, Trouble> {
    let started = Instant::now();
    let mut seen = std::collections::BTreeSet::new();
    for (looked, item) in q.iter().map_err(trouble)?.enumerate() {
        let raw = item.map_err(trouble)?;
        let unit = raw
            .get("_SYSTEMD_UNIT")
            .or_else(|| raw.get("_SYSTEMD_USER_UNIT"))
            .map(|u| clean(u, MAX_NAME))
            .filter(|u| !u.is_empty());
        seen.extend(unit);
        if seen.len() >= MOST_UNITS || looked >= search_looks || started.elapsed() > SEARCH_TIME {
            break;
        }
    }
    Ok(seen.into_iter().collect())
}

/// Whether the message of an entry has the text, whatever the case.
fn has_text(raw: &EntryRef, needle: &str) -> bool {
    raw.get("MESSAGE")
        .is_some_and(|m| String::from_utf8_lossy(m).to_lowercase().contains(needle))
}

/// The newest `PAGE` entries that pass, going back from `before` if there is one, as a page.
fn collect(
    mut q: JournalQuery,
    filter: &Filter,
    before: Option<&Position>,
    search_looks: usize,
) -> Result<Page, Trouble> {
    let needle = filter.text.as_ref().map(|t| t.to_lowercase());
    // Without a text the journal itself stops at the limit; with one the scan is bounded below.
    // One more than a page is asked for when there is a position, as it is skipped.
    if needle.is_none() {
        q.limit(PAGE + before.map_or(0, |_| 1 + 64));
    }
    let started = Instant::now();
    let (mut entries, mut looked, mut found_cursor) = (Vec::new(), 0_usize, before.is_none());
    let mut searched_to = None;
    for item in q.iter().map_err(trouble)? {
        let raw = item.map_err(trouble)?;
        looked += 1;
        if let Some(position) = before
            && !found_cursor
        {
            // Entries of the very moment already shown are skipped, up to and including the one
            // the page starts after.
            if raw.realtime_usec() > position.time {
                continue;
            }
            if raw.realtime_usec() == position.time {
                found_cursor = raw
                    .cursor()
                    .ok()
                    .is_some_and(|c| c.to_string() == position.cursor);
                continue;
            }
            found_cursor = true;
        }
        if needle.as_ref().is_none_or(|n| has_text(&raw, n))
            && let Some(entry) = entry_of(&raw)
        {
            entries.push(entry);
        }
        if entries.len() >= PAGE {
            break;
        }
        if needle.is_some() && (looked >= search_looks || started.elapsed() > SEARCH_TIME) {
            searched_to = Some(raw.realtime_usec());
            break;
        }
    }
    let exhausted = entries.len() < PAGE && searched_to.is_none();
    entries.reverse();
    Ok(Page {
        entries,
        exhausted,
        searched_to,
    })
}

impl Source for Disk {
    fn newest(&self, filter: &Filter, now: u64) -> Result<Page, Trouble> {
        let journal = self.open()?;
        collect(
            query(&journal, filter, now),
            filter,
            None,
            self.search_looks,
        )
    }

    fn older(&self, filter: &Filter, before: &Position, now: u64) -> Result<Page, Trouble> {
        let journal = self.open()?;
        let mut q = query(&journal, filter, now);
        q.until_realtime(before.time);
        collect(q, filter, Some(before), self.search_looks)
    }

    fn units(&self, filter: &Filter, now: u64) -> Result<Vec<String>, Trouble> {
        let journal = self.open()?;
        let wide = Filter {
            unit: None,
            text: None,
            ..filter.clone()
        };
        units_of(&query(&journal, &wide, now), self.search_looks)
    }

    fn after(&self, filter: &Filter, after: &Position) -> Result<Vec<Entry>, Trouble> {
        let journal = self.open()?;
        let cursor = sdjournal::Cursor::parse(&after.cursor).map_err(trouble)?;
        let mut q = query(&journal, filter, 0);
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
