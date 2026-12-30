//! What the history lists, and which of it a few typed words find. Nothing here talks to the bus.

use sysdeck_core::clipboard::Row;

/// Most characters of what is typed to search for.
pub const MOST_TYPED: usize = 64;
/// Most entries kept: the service never gives more than a hundred.
pub const MOST_ENTRIES: usize = 100;
/// Most characters of a label kept: the service cuts them at 48, but a reply is not trusted.
pub const MOST_LABEL: usize = 200;

/// An entry as the box knows it: its id and its label, never its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub label: String,
}

impl Entry {
    /// The entry of a row of `List`: the label is bounded and has no control characters.
    pub fn of((id, label, _): Row) -> Self {
        let label = label
            .chars()
            .take(MOST_LABEL)
            // The service takes them out, and a reply is not trusted (finding A-53).
            .filter(|c| !sysdeck_core::shown::is_hidden(*c))
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        Self { id, label }
    }
}

/// The entries that every typed word is found in (whatever the case), in the order of the
/// history, newest first. Gives the places in `entries`.
pub fn find(entries: &[Entry], typed: &str) -> Vec<usize> {
    let terms: Vec<String> = typed.split_whitespace().map(str::to_lowercase).collect();
    (0..entries.len())
        .filter(|&at| {
            let label = entries[at].label.to_lowercase();
            terms.iter().all(|term| label.contains(term))
        })
        .collect()
}

#[cfg(test)]
mod tests;
