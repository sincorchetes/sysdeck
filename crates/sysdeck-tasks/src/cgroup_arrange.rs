//! Turns the units and the processes into the rows of the tree.
//!
//! A cgroup lies inside its parent's, so the tree comes from the paths alone. Each process
//! hangs from the cgroup it runs in, before the cgroups that are inside it.

use std::collections::{HashMap, HashSet};

use sysdeck_core::{host::process::ProcessUsage, usage::UnitUsage};

use crate::{
    cgroup_filter,
    cgroup_procs::{is_placeable, order_processes},
    cgroups::{Item, Row},
    procs::matches as process_matches,
    sort::{self, SortKey},
};

/// From this much CPU a unit or a process is doing something: below it the number shows
/// as `0.0`.
const BUSY_CPU: f64 = 0.05;

/// The cgroup without a trailing slash; the root is the empty path.
pub(crate) fn path_of(unit: &UnitUsage) -> &str {
    unit.cgroup.trim_end_matches('/')
}

/// Where a row of the tree comes from, with how deep it sits.
enum Pending<'a> {
    Unit(usize, usize),
    Process(&'a ProcessUsage, usize),
}

/// The tree in display order: every cgroup right after its parent, the processes of a
/// cgroup before the cgroups inside it, the siblings of each kind sorted by `key`, and
/// nothing inside a folded cgroup. A cgroup whose parent is not listed (a unit that is
/// not running, or a directory that is no unit) sits under the nearest ancestor that is,
/// or at the top; so does a process.
#[cfg(test)]
pub fn arrange<'a>(
    units: &'a [UnitUsage],
    processes: &'a [ProcessUsage],
    key: SortKey,
    folded: &HashSet<String>,
) -> Vec<Row<'a>> {
    arrange_with(units, processes, key, folded, false, "")
}

/// The processes under the cgroup they are in, or under the nearest one above it that is
/// listed; those that are in none are loose, at the top.
fn place_processes<'a>(
    processes: &'a [ProcessUsage],
    by_path: &HashMap<&str, usize>,
) -> (HashMap<usize, Vec<&'a ProcessUsage>>, Vec<&'a ProcessUsage>) {
    let mut inside: HashMap<usize, Vec<&ProcessUsage>> = HashMap::new();
    let mut loose = Vec::new();
    for usage in processes.iter().filter(|p| is_placeable(p)) {
        let path = usage.process.cgroup.trim_end_matches('/');
        match by_path
            .get(path)
            .copied()
            .or_else(|| nearest_parent(path, by_path))
        {
            Some(unit) => inside.entry(unit).or_default().push(usage),
            None => loose.push(usage),
        }
    }
    (inside, loose)
}

/// Like [`arrange`], with only what matches `filter` (when not empty), and with `only_active` leaves out whatever is doing nothing: a
/// process under 0.1 % of a core, and a cgroup that neither uses CPU nor moves data over
/// the disk or the network and has nothing active inside. The cgroups above an active
/// one stay, however quiet they are, so that the tree still leads to it.
pub fn arrange_with<'a>(
    units: &'a [UnitUsage],
    processes: &'a [ProcessUsage],
    key: SortKey,
    folded: &HashSet<String>,
    only_active: bool,
    filter: &str,
) -> Vec<Row<'a>> {
    let mut by_path: HashMap<&str, usize> = HashMap::new();
    for (at, unit) in units.iter().enumerate() {
        by_path.entry(path_of(unit)).or_insert(at);
    }
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut parent_of: HashMap<usize, usize> = HashMap::new();
    let mut roots = Vec::new();
    for (at, unit) in units.iter().enumerate() {
        if by_path.get(path_of(unit)) != Some(&at) {
            continue; // the same cgroup twice: the first one stands for it
        }
        match nearest_parent(path_of(unit), &by_path) {
            Some(parent) => {
                children.entry(parent).or_default().push(at);
                parent_of.insert(at, parent);
            }
            None => roots.push(at),
        }
    }
    let (mut inside, mut loose) = place_processes(processes, &by_path);
    if !filter.is_empty() {
        let needle = filter.to_lowercase();
        let kept = cgroup_filter::kept(units, &inside, &parent_of, &needle);
        roots.retain(|at| kept.shown[*at]);
        children
            .values_mut()
            .for_each(|kids| kids.retain(|at| kept.shown[*at]));
        for (at, own) in inside.iter_mut() {
            if !kept.whole[*at] {
                own.retain(|usage| process_matches(usage, &needle));
            }
        }
        loose.retain(|usage| process_matches(usage, &needle));
    }
    if only_active {
        let active = active_units(units, &inside, &parent_of);
        roots.retain(|at| active[*at]);
        children
            .values_mut()
            .for_each(|kids| kids.retain(|at| active[*at]));
        inside
            .values_mut()
            .for_each(|own| own.retain(|usage| busy_process(usage)));
        loose.retain(|usage| busy_process(usage));
    }
    let by_key = |a: &usize, b: &usize| sort::order(&units[*a], &units[*b], key);
    roots.sort_by(by_key);
    children.values_mut().for_each(|kids| kids.sort_by(by_key));
    let by_process = |a: &&ProcessUsage, b: &&ProcessUsage| order_processes(a, b, key);
    loose.sort_by(by_process);
    inside.values_mut().for_each(|own| own.sort_by(by_process));

    let mut rows = Vec::with_capacity(units.len() + processes.len());
    let mut stack: Vec<Pending> = loose
        .into_iter()
        .rev()
        .map(|usage| Pending::Process(usage, 0))
        .chain(roots.into_iter().rev().map(|at| Pending::Unit(at, 0)))
        .collect();
    while let Some(next) = stack.pop() {
        match next {
            Pending::Process(usage, depth) => rows.push(Row {
                item: Item::Process(usage),
                depth,
                has_children: false,
            }),
            Pending::Unit(at, depth) => {
                let unit = &units[at];
                let kids = children.remove(&at).unwrap_or_default();
                let own = inside.remove(&at).unwrap_or_default();
                rows.push(Row {
                    item: Item::Unit(unit),
                    depth,
                    has_children: !kids.is_empty() || !own.is_empty(),
                });
                if !folded.contains(path_of(unit)) {
                    // The stack pops the last pushed first: processes, then cgroups.
                    stack.extend(
                        kids.into_iter()
                            .rev()
                            .map(|kid| Pending::Unit(kid, depth + 1)),
                    );
                    stack.extend(
                        own.into_iter()
                            .rev()
                            .map(|usage| Pending::Process(usage, depth + 1)),
                    );
                }
            }
        }
    }
    rows
}

/// Which units are active, or have something active inside them (a process or another
/// cgroup), by their position in `units`.
fn active_units(
    units: &[UnitUsage],
    inside: &HashMap<usize, Vec<&ProcessUsage>>,
    parent_of: &HashMap<usize, usize>,
) -> Vec<bool> {
    let mut active = vec![false; units.len()];
    let busy_units = units
        .iter()
        .enumerate()
        .filter(|(_, unit)| busy_unit(unit))
        .map(|(at, _)| at);
    let with_busy_processes = inside
        .iter()
        .filter(|(_, own)| own.iter().any(|usage| busy_process(usage)))
        .map(|(at, _)| *at);
    for from in busy_units.chain(with_busy_processes) {
        let mut at = Some(from);
        while let Some(unit) = at.filter(|unit| !active[*unit]) {
            active[unit] = true;
            at = parent_of.get(&unit).copied();
        }
    }
    active
}

fn busy_unit(unit: &UnitUsage) -> bool {
    unit.cpu_percent.is_some_and(|cpu| cpu >= BUSY_CPU) || !unit.rates.is_idle()
}

fn busy_process(usage: &ProcessUsage) -> bool {
    usage.cpu_percent.is_some_and(|cpu| cpu >= BUSY_CPU)
}

/// The unit of the nearest enclosing cgroup of `path` that is listed.
fn nearest_parent(path: &str, by_path: &HashMap<&str, usize>) -> Option<usize> {
    let mut above = path;
    while let Some(cut) = above.rfind('/') {
        above = &above[..cut];
        if let Some(parent) = by_path.get(above) {
            return Some(*parent);
        }
    }
    None
}

#[cfg(test)]
mod tests;
