//! Gathering from a query: a page of entries, or the units that wrote.

use std::time::Instant;

use sdjournal::{EntryRef, JournalQuery};

use super::{PAGE, SEARCH_TIME, UNIT_FIELDS, entry_of, trouble};
use crate::model::{Filter, MAX_NAME, Page, Position, Trouble, clean};

/// Most units a list holds.
const MOST_UNITS: usize = 1000;

/// The units seen in the newest entries, as far as a search may look.
pub(super) fn units_of(
    q: JournalQuery,
    floor: u64,
    search_looks: usize,
) -> Result<Vec<String>, Trouble> {
    let started = Instant::now();
    let mut seen = std::collections::BTreeSet::new();
    for (looked, item) in q.iter().map_err(trouble)?.enumerate() {
        let raw = item.map_err(trouble)?;
        if raw.realtime_usec() < floor {
            break;
        }
        seen.extend(
            UNIT_FIELDS
                .iter()
                .filter_map(|field| raw.get(field))
                .map(|unit| clean(unit, MAX_NAME))
                .filter(|unit| !unit.is_empty()),
        );
        if seen.len() >= MOST_UNITS || looked >= search_looks || started.elapsed() > SEARCH_TIME {
            break;
        }
    }
    Ok(seen.into_iter().collect())
}

/// Whether the message of an entry has the text, whatever the case.
pub(super) fn has_text(raw: &EntryRef, needle: &str) -> bool {
    raw.get("MESSAGE")
        .is_some_and(|m| String::from_utf8_lossy(m).to_lowercase().contains(needle))
}

/// The newest `PAGE` entries that pass, going back from `before` if there is one, as a page.
pub(super) fn collect(
    mut q: JournalQuery,
    filter: &Filter,
    before: Option<&Position>,
    floor: u64,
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
        if raw.realtime_usec() < floor {
            break;
        }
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
