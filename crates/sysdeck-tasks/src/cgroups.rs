//! The state of the cgroup tree and how its rows are ordered.
//!
//! A cgroup lies inside its parent's, so the tree comes from the paths alone:
//! `/user.slice/user-1000.slice` is the parent of `/user.slice/user-1000.slice/session-2.scope`.
//! The values of a cgroup already include those inside it, so nothing is added up here.
//! Each process hangs from the cgroup it runs in, before the cgroups that are inside it.

use std::collections::{HashMap, HashSet};

use crossterm::event::KeyCode;
use sysdeck_core::{host::process::ProcessUsage, usage::UnitUsage};
use sysdeck_panel::{Load, PAGE};

pub use crate::cgroup_procs::{listed, placeable};
use crate::{
    cgroup_job::CgroupReading,
    cgroup_procs::{is_placeable, order_processes},
    limit_prompt::LimitPrompt,
    sort::{self, SortKey},
    trends::Trends,
    unit_action::{UnitMenu, UnitOutcome},
};

#[derive(Debug)]
pub struct CgroupView {
    pub list: Load<CgroupReading>,
    pub sort: SortKey,
    /// The highlighted row. It can point past the end when the tree shrinks, so read it
    /// through [`CgroupView::selected_index`].
    pub selected: usize,
    /// The cgroups whose insides are hidden.
    pub folded: HashSet<String>,
    /// Whether the processes hang from their cgroups, or only the cgroups are shown.
    pub show_processes: bool,
    /// The menu of actions on a unit, while it is open.
    pub menu: Option<UnitMenu>,
    /// The prompt for a limit on a unit, while it is open.
    pub limit: Option<LimitPrompt>,
    /// The CPU each cgroup had at the readings so far.
    pub trends: Trends,
    /// What came of the last action on a unit, until the next key.
    pub outcome: Option<UnitOutcome>,
}

impl Default for CgroupView {
    fn default() -> Self {
        Self {
            list: Load::Idle,
            sort: SortKey::default(),
            selected: 0,
            folded: HashSet::new(),
            show_processes: true,
            menu: None,
            limit: None,
            trends: Trends::default(),
            outcome: None,
        }
    }
}

/// What a row of the tree is: a cgroup or a process in one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Item<'a> {
    Unit(&'a UnitUsage),
    Process(&'a ProcessUsage),
}

/// A row to show, how deep it sits, and whether it has others inside.
#[derive(Debug, PartialEq)]
pub struct Row<'a> {
    pub item: Item<'a>,
    pub depth: usize,
    pub has_children: bool,
}

impl<'a> Row<'a> {
    /// The cgroup, if this row is one.
    pub fn unit(&self) -> Option<&'a UnitUsage> {
        match self.item {
            Item::Unit(unit) => Some(unit),
            Item::Process(_) => None,
        }
    }

    /// The process, if this row is one.
    pub fn process(&self) -> Option<&'a ProcessUsage> {
        match self.item {
            Item::Process(usage) => Some(usage),
            Item::Unit(_) => None,
        }
    }
}

impl CgroupView {
    /// The rows to show now, none until the reading is ready.
    pub fn rows<'a>(&'a self, processes: &'a [ProcessUsage]) -> Vec<Row<'a>> {
        match &self.list {
            Load::Ready(reading) => {
                let processes = if self.show_processes { processes } else { &[] };
                arrange(&reading.units, processes, self.sort, &self.folded)
            }
            _ => vec![],
        }
    }

    /// The highlighted row among `rows` rows, kept inside them.
    pub fn selected_index(&self, rows: usize) -> usize {
        self.selected.min(rows.saturating_sub(1))
    }

    /// Moves the highlight by a scrolling key. `false` if `code` is not one.
    pub fn navigate(&mut self, code: KeyCode, processes: &[ProcessUsage]) -> bool {
        let rows = self.rows(processes).len();
        let at = self.selected_index(rows);
        let to = match code {
            KeyCode::Down | KeyCode::Char('j') => at + 1,
            KeyCode::Up | KeyCode::Char('k') => at.saturating_sub(1),
            KeyCode::PageDown => at + PAGE,
            KeyCode::PageUp => at.saturating_sub(PAGE),
            _ => return false,
        };
        self.selected = to.min(rows.saturating_sub(1));
        true
    }

    /// The process on the highlighted row, if it is one and not a cgroup.
    pub fn selected_process<'a>(
        &'a self,
        processes: &'a [ProcessUsage],
    ) -> Option<&'a ProcessUsage> {
        let rows = self.rows(processes);
        rows.get(self.selected_index(rows.len()))?.process()
    }

    /// The cgroup on the highlighted row, if it is one and not a process.
    pub fn selected_unit<'a>(&'a self, processes: &'a [ProcessUsage]) -> Option<&'a UnitUsage> {
        let rows = self.rows(processes);
        rows.get(self.selected_index(rows.len()))?.unit()
    }

    /// Takes a new reading, keeping what is folded.
    pub fn receive(&mut self, result: Result<CgroupReading, String>) {
        self.list = match result {
            Ok(reading) => {
                self.trends.remember(&reading);
                Load::Ready(reading)
            }
            Err(reason) => Load::Failed(reason),
        };
    }

    /// Whether the insides of this cgroup are hidden.
    pub fn is_folded(&self, unit: &UnitUsage) -> bool {
        self.folded.contains(path_of(unit))
    }

    /// Hides the insides of the highlighted cgroup, or shows them again. Does nothing
    /// for a process, or for a cgroup with nothing inside.
    pub fn toggle_fold(&mut self, processes: &[ProcessUsage]) {
        let rows = self.rows(processes);
        let Some(row) = rows.get(self.selected_index(rows.len())) else {
            return;
        };
        let Some(unit) = row.unit().filter(|_| row.has_children) else {
            return;
        };
        let path = path_of(unit).to_owned();
        if !self.folded.remove(&path) {
            self.folded.insert(path);
        }
    }

    /// Shows the processes in their cgroups, or only the cgroups.
    pub fn toggle_processes(&mut self) {
        self.show_processes = !self.show_processes;
    }
}

/// The cgroup without a trailing slash; the root is the empty path.
fn path_of(unit: &UnitUsage) -> &str {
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
pub fn arrange<'a>(
    units: &'a [UnitUsage],
    processes: &'a [ProcessUsage],
    key: SortKey,
    folded: &HashSet<String>,
) -> Vec<Row<'a>> {
    let mut by_path: HashMap<&str, usize> = HashMap::new();
    for (at, unit) in units.iter().enumerate() {
        by_path.entry(path_of(unit)).or_insert(at);
    }
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut roots = Vec::new();
    for (at, unit) in units.iter().enumerate() {
        if by_path.get(path_of(unit)) != Some(&at) {
            continue; // the same cgroup twice: the first one stands for it
        }
        match nearest_parent(path_of(unit), &by_path) {
            Some(parent) => children.entry(parent).or_default().push(at),
            None => roots.push(at),
        }
    }
    let mut inside: HashMap<usize, Vec<&ProcessUsage>> = HashMap::new();
    let mut loose = Vec::new();
    for usage in processes.iter().filter(|p| is_placeable(p)) {
        let path = usage.process.cgroup.trim_end_matches('/');
        match by_path
            .get(path)
            .copied()
            .or_else(|| nearest_parent(path, &by_path))
        {
            Some(unit) => inside.entry(unit).or_default().push(usage),
            None => loose.push(usage),
        }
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
