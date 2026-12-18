//! The lines of the box, from the top: the same words as the rest of sysdeck.

use rust_i18n::t;
use sysdeck_overlay::Role;

use crate::search::{Phase, Search};

const CURSOR: char = '▏';
/// Most entries drawn at once; the list moves with the one that is chosen.
pub const ROWS: usize = 8;

pub(crate) fn words(search: &Search) -> Vec<(String, Role)> {
    let mut lines = vec![(t!("title").into_owned(), Role::Title)];
    if search.phase == Phase::Failed {
        lines.push((t!("not_running").into_owned(), Role::Wrong));
        lines.push((String::new(), Role::Gap));
        lines.push((t!("help_closed").into_owned(), Role::Quiet));
        return lines;
    }
    lines.push((
        format!("{}{}{CURSOR}", t!("search"), search.typed),
        Role::Typed,
    ));
    lines.push((String::new(), Role::Gap));
    lines.extend(rows(search));
    lines.push((String::new(), Role::Gap));
    lines.push((t!("help").into_owned(), Role::Quiet));
    lines
}

/// The entries that are found, the chosen one marked, as many as fit around it.
fn rows(search: &Search) -> Vec<(String, Role)> {
    let found = search.found();
    if found.is_empty() {
        return vec![(t!("no_matches").into_owned(), Role::Quiet)];
    }
    let chosen = search.selected;
    let first = (chosen + 1).saturating_sub(ROWS);
    found
        .iter()
        .enumerate()
        .skip(first)
        .take(ROWS)
        .map(|(place, &at)| {
            let (mark, role) = if place == chosen {
                ('>', Role::What)
            } else {
                (' ', Role::Quiet)
            };
            (format!("{mark} {}", search.entries[at].label), role)
        })
        .collect()
}

#[cfg(test)]
mod tests;
