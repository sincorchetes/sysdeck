//! The query a filter stands for. Every term is a field the journal keeps, so it is answered
//! from its indexes.

use sdjournal::{Journal, JournalQuery};

use super::hex;
use crate::model::{Boot, Filter};

/// The fields that say which unit an entry is about, in the system's manager or a user's.
pub(super) const UNIT_FIELDS: [&str; 6] = [
    "_SYSTEMD_UNIT",
    "UNIT",
    "OBJECT_SYSTEMD_UNIT",
    "_SYSTEMD_USER_UNIT",
    "USER_UNIT",
    "OBJECT_SYSTEMD_USER_UNIT",
];

/// The boot that is running: the one of the newest entry of the journal.
fn current_boot(journal: &Journal) -> Option<String> {
    let mut q = journal.query();
    q.reverse(true).limit(1);
    let newest = q.iter().ok()?.next()?.ok()?;
    Some(hex(&newest.boot_id()))
}

/// The query for a filter, newest first. Every term is a field the journal itself keeps, so it is
/// answered from its indexes.
pub(super) fn query(journal: &Journal, filter: &Filter) -> JournalQuery {
    let mut q = journal.query();
    q.reverse(true);
    if let (Boot::Current, Some(boot)) = (filter.boot, current_boot(journal)) {
        q.match_exact("_BOOT_ID", boot.as_bytes());
    }
    match_levels_and_unit(&mut q, filter);
    if let Some(until) = filter.range.until {
        q.until_realtime(until);
    }
    q
}

/// The oldest moment that passes, in microseconds; zero when there is none.
///
/// It is not given to the library: with branches for the priorities and every boot, a query
/// with a start takes seconds to give its first entry. Entries come newest first, so whoever
/// reads stops when it crosses this.
pub(super) fn floor(filter: &Filter, now: u64) -> u64 {
    if !filter.range.is_open() {
        return filter.range.since.unwrap_or(0);
    }
    filter.window.seconds().map_or(0, |seconds| {
        now.saturating_sub(seconds.saturating_mul(1_000_000))
    })
}

/// The priorities that pass and the unit asked for. The journal joins the branches with OR and
/// everything else with AND, so each branch is one priority together with one way of naming
/// the unit.
fn match_levels_and_unit(q: &mut JournalQuery, filter: &Filter) {
    let priorities: Vec<Option<u8>> = match filter.level.priorities() {
        Some(range) => range.map(Some).collect(),
        None => vec![None],
    };
    let fields: Vec<Option<&str>> = match filter.unit {
        Some(_) => UNIT_FIELDS.iter().copied().map(Some).collect(),
        None => vec![None],
    };
    for priority in &priorities {
        for field in &fields {
            if priority.is_none() && field.is_none() {
                continue;
            }
            q.or_group(|g| {
                if let Some(priority) = priority {
                    g.match_exact("PRIORITY", priority.to_string().as_bytes());
                }
                if let (Some(field), Some(unit)) = (field, &filter.unit) {
                    g.match_exact(field, unit.as_bytes());
                }
            });
        }
    }
}
