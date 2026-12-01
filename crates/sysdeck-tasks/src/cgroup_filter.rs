//! Narrowing the tree to what matches the text typed in the filter.
//!
//! A cgroup matches by its name or its path. What matches stays with everything inside it,
//! and the cgroups above it stay too, so the tree still leads to it. A process matches as
//! in the process view.

use std::collections::HashMap;

use sysdeck_core::{host::process::ProcessUsage, usage::UnitUsage};

use crate::procs::matches as process_matches;

/// Which cgroups stay, by their position in the units.
pub(crate) struct Kept {
    /// The cgroups to show: those that match, those inside one that matches, and those
    /// with a match inside.
    pub shown: Vec<bool>,
    /// The cgroups that match or lie inside one that does: all their processes stay.
    pub whole: Vec<bool>,
}

/// `needle` is the filter, already lowercase and not empty.
pub(crate) fn kept(
    units: &[UnitUsage],
    inside: &HashMap<usize, Vec<&ProcessUsage>>,
    parent_of: &HashMap<usize, usize>,
    needle: &str,
) -> Kept {
    let own_match = |at: usize| {
        let unit = &units[at];
        unit.name.to_lowercase().contains(needle) || unit.cgroup.to_lowercase().contains(needle)
    };
    let whole: Vec<bool> = (0..units.len())
        .map(|from| {
            let mut at = Some(from);
            while let Some(unit) = at {
                if own_match(unit) {
                    return true;
                }
                at = parent_of.get(&unit).copied();
            }
            false
        })
        .collect();
    let mut shown = whole.clone();
    let with_match_inside = inside
        .iter()
        .filter(|(_, own)| own.iter().any(|usage| process_matches(usage, needle)))
        .map(|(at, _)| *at);
    let matching = (0..units.len()).filter(|at| whole[*at]);
    for from in matching.chain(with_match_inside).collect::<Vec<_>>() {
        let mut at = Some(from);
        while let Some(unit) = at {
            shown[unit] = true;
            at = parent_of.get(&unit).copied();
        }
    }
    Kept { shown, whole }
}

#[cfg(test)]
mod tests;
