//! The state of the cgroup tree and how its rows are ordered.
//!
//! A cgroup lies inside its parent's, so the tree comes from the paths alone:
//! `/user.slice/user-1000.slice` is the parent of `/user.slice/user-1000.slice/session-2.scope`.
//! The values of a cgroup already include those inside it, so nothing is added up here.
//! Each process hangs from the cgroup it runs in, before the cgroups that are inside it.

use std::collections::HashSet;

use crossterm::event::KeyCode;
use sysdeck_core::{host::process::ProcessUsage, usage::UnitUsage};
use sysdeck_panel::{Load, PAGE};

#[cfg(test)]
pub use crate::cgroup_arrange::arrange;
pub use crate::cgroup_procs::{listed, placeable};
use crate::{
    cgroup_arrange::{arrange_with, path_of},
    cgroup_job::CgroupReading,
    limit_prompt::LimitPrompt,
    sort::SortKey,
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
    /// Whether what is doing nothing is left out, to see what is working.
    pub only_active: bool,
    /// The text the tree is narrowed to; empty shows everything. Its own, apart from the
    /// process view's.
    pub filter: String,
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
            only_active: false,
            filter: String::new(),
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
                arrange_with(
                    &reading.units,
                    processes,
                    self.sort,
                    &self.folded,
                    self.only_active,
                    &self.filter,
                )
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

    /// Leaves out what is doing nothing, or shows everything again.
    pub fn toggle_active_only(&mut self) {
        self.only_active = !self.only_active;
        self.selected = 0;
    }
}

#[cfg(test)]
mod tests;
