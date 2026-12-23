//! How a word is found in a path, and how well. Case is ignored. The common path (a path of ASCII,
//! a word of ASCII) compares the bytes as they are and makes nothing, because it runs once for each
//! entry of the index; only a path that has something else pays for a lower-case copy of itself.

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
struct Ops {
    equals: fn(&str, &str) -> bool,
    starts: fn(&str, &str) -> bool,
    contains: fn(&str, &str) -> bool,
}

/// For text as it is, with a word in lower case that is ASCII: the case of ASCII is ignored.
const IGNORING_ASCII_CASE: Ops = Ops {
    equals: |text, word| text.eq_ignore_ascii_case(word),
    starts: |text, word| {
        text.as_bytes()
            .get(..word.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(word.as_bytes()))
    },
    contains: |text, word| {
        word.is_empty()
            || text
                .as_bytes()
                .windows(word.len())
                .any(|window| window.eq_ignore_ascii_case(word.as_bytes()))
    },
};

/// For text that is already in lower case.
const AS_IT_IS: Ops = Ops {
    equals: |text, word| text == word,
    starts: |text, word| text.starts_with(word),
    contains: |text, word| text.contains(word),
};

/// How well `word` (in lower case) is found in `path`, if it is.
pub(crate) fn level_of(path: &str, word: &str) -> Option<Level> {
    if path.is_ascii() {
        // A word that is not ASCII is not in text that is: no lower case of ASCII is not ASCII.
        if !word.is_ascii() {
            return None;
        }
        level_in(path, word, &IGNORING_ASCII_CASE)
    } else {
        level_in(&path.to_lowercase(), word, &AS_IT_IS)
    }
}

fn level_in(path: &str, word: &str, ops: &Ops) -> Option<Level> {
    let name = path.rsplit('/').next().unwrap_or(path);
    if (ops.equals)(name, word) {
        Some(Level::NameExact)
    } else if (ops.starts)(name, word) {
        Some(Level::NamePrefix)
    } else if (ops.contains)(name, word) {
        Some(Level::NameContains)
    } else if (ops.contains)(path, word) {
        Some(Level::PathContains)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
