//! The lines of the box, from the top: the same words as the rest of sysdeck.

use rust_i18n::t;
use sysdeck_overlay::Role;

use crate::search::{Fail, Phase, Search};

const CURSOR: char = '▏';
/// Most entries drawn at once; the list moves with the one that is chosen.
pub const ROWS: usize = 8;

pub(crate) fn words(search: &Search) -> Vec<(String, Role)> {
    let mut lines = vec![(t!("title").into_owned(), Role::Title)];
    match search.phase {
        Phase::Failed(fail) => {
            lines.push((failure(fail), Role::Wrong));
            lines.push((String::new(), Role::Gap));
            lines.push((t!("help_closed").into_owned(), Role::Quiet));
        }
        _ => {
            lines.push((
                format!("{}{}{CURSOR}", t!("search"), search.typed),
                Role::Typed,
            ));
            lines.push((String::new(), Role::Gap));
            lines.extend(rows(search));
            lines.push((String::new(), Role::Gap));
            lines.push((t!("help").into_owned(), Role::Quiet));
        }
    }
    lines
}

fn failure(fail: Fail) -> String {
    match fail {
        Fail::NoVault => t!("no_vault"),
        Fail::Locked => t!("locked"),
        Fail::Bus => t!("bus"),
    }
    .into_owned()
}

/// The entries that are found, the chosen one marked, as many as fit around it.
fn rows(search: &Search) -> Vec<(String, Role)> {
    let found = search.found();
    if found.is_empty() {
        return vec![(t!("no_matches").into_owned(), Role::Quiet)];
    }
    let chosen = search.selected.min(found.len() - 1);
    let first = (chosen + 1).saturating_sub(ROWS);
    found
        .iter()
        .enumerate()
        .skip(first)
        .take(ROWS)
        .map(|(place, &at)| {
            let entry = &search.entries[at];
            let mark = if place == chosen { '>' } else { ' ' };
            let mut line = format!("{mark} {}", entry.name);
            if !entry.user.is_empty() {
                line.push_str(&format!("  ·  {}", entry.user));
            }
            if entry.one_time {
                line.push_str(&format!("  ·  {}", t!("code")));
            }
            let role = if place == chosen {
                Role::What
            } else {
                Role::Quiet
            };
            (line, role)
        })
        .collect()
}

#[cfg(test)]
mod tests;
