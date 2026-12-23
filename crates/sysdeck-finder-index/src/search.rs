//! The search: which entries have all the words of a question, best first, no more than
//! [`MAX_RESULTS`]. It is one walk over the entries in memory (no index of its own to keep), which for
//! a million paths takes tens of milliseconds.
//!
//! **The order** is a total one, so that the same question over the same index gives the same list
//! before it is cut: first how well the words were found (the worst of them counts, so a question is as
//! good as its weakest word), then the shorter path, then the path itself, byte by byte.

use std::cmp::Ordering;

use crate::matching::{Level, level_of};
use crate::model::{Entry, Index};
use crate::query::Query;

/// The most results of a search.
pub const MAX_RESULTS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit<'a> {
    pub entry: &'a Entry,
    /// How well the question was found in it: the worst of its words.
    pub level: Level,
}

/// The best [`MAX_RESULTS`] entries that have every word of `query`.
pub fn search<'a>(index: &'a Index, query: &Query) -> Vec<Hit<'a>> {
    search_with(index, query, MAX_RESULTS)
}

pub fn search_with<'a>(index: &'a Index, query: &Query, most: usize) -> Vec<Hit<'a>> {
    let mut hits: Vec<Hit<'a>> = index
        .entries
        .iter()
        .filter_map(|entry| level_of_all(&entry.path, query).map(|level| Hit { entry, level }))
        .collect();
    if hits.len() > most {
        // The best `most` are put first without sorting the rest: only they are shown.
        hits.select_nth_unstable_by(most, better_first);
        hits.truncate(most);
    }
    hits.sort_unstable_by(better_first);
    hits
}

/// How well the path has all the words: the worst level among them, or none if one is missing.
fn level_of_all(path: &str, query: &Query) -> Option<Level> {
    let mut worst = Level::NameExact;
    for word in query.words() {
        worst = worst.max(level_of(path, word)?);
    }
    Some(worst)
}

fn better_first(a: &Hit<'_>, b: &Hit<'_>) -> Ordering {
    a.level
        .cmp(&b.level)
        .then_with(|| a.entry.path.len().cmp(&b.entry.path.len()))
        .then_with(|| a.entry.path.cmp(&b.entry.path))
}

#[cfg(test)]
mod tests;
