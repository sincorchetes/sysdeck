//! The state of the cgroup tree and how its rows are ordered.
//!
//! A cgroup lies inside its parent's, so the tree comes from the paths alone:
//! `/user.slice/user-1000.slice` is the parent of `/user.slice/user-1000.slice/session-2.scope`.
//! The values of a cgroup already include those inside it, so nothing is added up here.

use std::collections::{HashMap, HashSet};

use crossterm::event::KeyCode;
use sysdeck_core::usage::UnitUsage;
use sysdeck_panel::{Load, PAGE};

use crate::{
    cgroup_job::CgroupReading,
    sort::{self, SortKey},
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
}

impl Default for CgroupView {
    fn default() -> Self {
        Self {
            list: Load::Idle,
            sort: SortKey::default(),
            selected: 0,
            folded: HashSet::new(),
        }
    }
}

/// A cgroup to show, how deep it sits, and whether it has others inside.
#[derive(Debug, PartialEq)]
pub struct Row<'a> {
    pub usage: &'a UnitUsage,
    pub depth: usize,
    pub has_children: bool,
}

impl CgroupView {
    /// The rows to show now, none until the reading is ready.
    pub fn rows(&self) -> Vec<Row<'_>> {
        match &self.list {
            Load::Ready(reading) => arrange(&reading.units, self.sort, &self.folded),
            _ => vec![],
        }
    }

    /// The highlighted row among `rows` rows, kept inside them.
    pub fn selected_index(&self, rows: usize) -> usize {
        self.selected.min(rows.saturating_sub(1))
    }

    /// Moves the highlight by a scrolling key. `false` if `code` is not one.
    pub fn navigate(&mut self, code: KeyCode) -> bool {
        let rows = self.rows().len();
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

    /// Takes a new reading, keeping what is folded.
    pub fn receive(&mut self, result: Result<CgroupReading, String>) {
        self.list = match result {
            Ok(reading) => Load::Ready(reading),
            Err(reason) => Load::Failed(reason),
        };
    }

    /// Whether the insides of this cgroup are hidden.
    pub fn is_folded(&self, unit: &UnitUsage) -> bool {
        self.folded.contains(path_of(unit))
    }

    /// Hides the insides of the highlighted cgroup, or shows them again. Does nothing
    /// for one with nothing inside.
    pub fn toggle_fold(&mut self) {
        let rows = self.rows();
        let Some(row) = rows.get(self.selected_index(rows.len())) else {
            return;
        };
        if !row.has_children {
            return;
        }
        let path = path_of(row.usage).to_owned();
        if !self.folded.remove(&path) {
            self.folded.insert(path);
        }
    }
}

/// The cgroup without a trailing slash; the root is the empty path.
fn path_of(unit: &UnitUsage) -> &str {
    unit.cgroup.trim_end_matches('/')
}

/// The units in display order: every cgroup right after its parent, the siblings sorted
/// by `key`, and nothing inside a folded one. A cgroup whose parent is not listed (a
/// unit that is not running, or a directory that is no unit) sits under the nearest
/// ancestor that is, or at the top.
pub fn arrange<'a>(units: &'a [UnitUsage], key: SortKey, folded: &HashSet<String>) -> Vec<Row<'a>> {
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
    let by_key = |a: &usize, b: &usize| sort::order(&units[*a], &units[*b], key);
    roots.sort_by(by_key);
    for siblings in children.values_mut() {
        siblings.sort_by(by_key);
    }
    let mut rows = Vec::with_capacity(units.len());
    let mut stack: Vec<(usize, usize)> = roots.into_iter().rev().map(|at| (at, 0)).collect();
    while let Some((at, depth)) = stack.pop() {
        let unit = &units[at];
        let inside = children.remove(&at).unwrap_or_default();
        rows.push(Row {
            usage: unit,
            depth,
            has_children: !inside.is_empty(),
        });
        if !folded.contains(path_of(unit)) {
            stack.extend(inside.into_iter().rev().map(|kid| (kid, depth + 1)));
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
