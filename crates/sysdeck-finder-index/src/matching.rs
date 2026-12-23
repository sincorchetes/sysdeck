//! How the words of a question are found in a path, and how well. Case is ignored.
//!
//! This runs once for each entry of the index, up to two million, so it is written for the entry that
//! does **not** match, which is nearly all of them: it takes one pass over the path to see whether the
//! word is there at all, and only an entry that has it is classified. The common path (a path of ASCII,
//! words of ASCII) compares the bytes as they are and makes nothing; only a path that has something else
//! pays for a lower-case copy of itself.

use crate::query::Query;

/// How a word was found, the best first: the order of the results follows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// The name is the word.
    NameExact,
    /// The name starts with the word.
    NamePrefix,
    /// The name has the word.
    NameContains,
    /// Only the folders above have the word.
    PathContains,
}

/// The comparisons that are used on a path, in one of two ways.
pub(crate) struct Ops {
    pub(crate) equals: fn(&str, &str) -> bool,
    pub(crate) starts: fn(&str, &str) -> bool,
    pub(crate) contains: fn(&str, &str) -> bool,
}

/// For text as it is, with a word in lower case that is ASCII: the case of ASCII is ignored.
pub(crate) const IGNORING_ASCII_CASE: Ops = Ops {
    equals: |text, word| text.eq_ignore_ascii_case(word),
    starts: |text, word| {
        text.as_bytes()
            .get(..word.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(word.as_bytes()))
    },
    contains: contains_ignoring_ascii_case,
};

/// For text that is already in lower case.
pub(crate) const AS_IT_IS: Ops = Ops {
    equals: |text, word| text == word,
    starts: |text, word| text.starts_with(word),
    contains: |text, word| text.contains(word),
};

/// Whether `text` has `word` (in lower case), ignoring the case of ASCII. A byte that is not the first
/// of the word is passed over with one comparison, which is what nearly every byte of nearly every path
/// is.
fn contains_ignoring_ascii_case(text: &str, word: &str) -> bool {
    let Some((&first, rest)) = word.as_bytes().split_first() else {
        return true;
    };
    let bytes = text.as_bytes();
    bytes.iter().enumerate().any(|(at, byte)| {
        byte.to_ascii_lowercase() == first
            && bytes
                .get(at + 1..at + word.len())
                .is_some_and(|tail| tail.eq_ignore_ascii_case(rest))
    })
}

/// How well all the words of `query` are found in `path`: the worst of them, or none if one is missing.
pub(crate) fn level_of_all(path: &str, query: &Query) -> Option<Level> {
    if path.is_ascii() {
        // A word that is not ASCII is not in text that is: no byte of it is the first of such a word.
        worst_level(path, query, &IGNORING_ASCII_CASE)
    } else {
        worst_level(&path.to_lowercase(), query, &AS_IT_IS)
    }
}

fn worst_level(path: &str, query: &Query, ops: &Ops) -> Option<Level> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let mut worst = Level::NameExact;
    for word in query.words() {
        worst = worst.max(level_in(path, name, word, ops)?);
    }
    Some(worst)
}

fn level_in(path: &str, name: &str, word: &str, ops: &Ops) -> Option<Level> {
    // What has the word in its name has it in its path: the path is looked at first.
    if !(ops.contains)(path, word) {
        return None;
    }
    Some(if (ops.equals)(name, word) {
        Level::NameExact
    } else if (ops.starts)(name, word) {
        Level::NamePrefix
    } else if (ops.contains)(name, word) {
        Level::NameContains
    } else {
        Level::PathContains
    })
}

#[cfg(test)]
mod tests;
