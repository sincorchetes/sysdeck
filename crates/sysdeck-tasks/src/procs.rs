//! The process view's state, and how its rows are ordered (flat or as a tree).

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
};

use crossterm::event::KeyCode;
use sysdeck_core::host::process::ProcessUsage;
use sysdeck_panel::{Load, PAGE};

use crate::{
    detail::Detail,
    menu::{NiceMenu, SignalMenu},
    nice::NiceOutcome,
    scope::{Scope, ScopeNote},
    signals::{Outcome, Target},
};

/// What the process list is sorted by. Biggest first, except `Pid` and `Name`, which
/// go upwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcSort {
    #[default]
    Cpu,
    Memory,
    Io,
    Pid,
    Name,
}

impl ProcSort {
    const ALL: [ProcSort; 5] = [
        ProcSort::Cpu,
        ProcSort::Memory,
        ProcSort::Io,
        ProcSort::Pid,
        ProcSort::Name,
    ];

    /// The next key, wrapping around after the last.
    pub fn next(self) -> ProcSort {
        let at = Self::ALL.iter().position(|k| *k == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

#[derive(Debug)]
pub struct ProcessView {
    pub list: Load<Vec<ProcessUsage>>,
    pub sort: ProcSort,
    pub tree: bool,
    /// Only the processes that contain this text are shown; empty shows them all.
    pub filter: String,
    /// Whether keys are being typed into the filter.
    pub editing: bool,
    /// The highlighted row. It can point past the end when the list shrinks, so read
    /// it through [`ProcessView::selected_index`].
    pub selected: usize,
    /// The process whose detail is open, if any.
    pub detail: Option<Detail>,
    /// Whose processes the list holds.
    pub scope: Scope,
    /// Why the list is not every process, after asking for them.
    pub note: Option<ScopeNote>,
    /// The menu of signals, while it is open.
    pub menu: Option<SignalMenu>,
    /// What came of the last signal, until the next key.
    pub outcome: Option<Outcome>,
    /// The menu of nicenesses, while it is open.
    pub nice_menu: Option<NiceMenu>,
    /// What came of the last niceness change, until the next key.
    pub nice_outcome: Option<NiceOutcome>,
}

impl Default for ProcessView {
    fn default() -> Self {
        Self {
            list: Load::Idle,
            sort: ProcSort::default(),
            tree: false,
            filter: String::new(),
            editing: false,
            selected: 0,
            detail: None,
            scope: Scope::default(),
            note: None,
            menu: None,
            outcome: None,
            nice_menu: None,
            nice_outcome: None,
        }
    }
}

impl ProcessView {
    /// The rows to show now, none until the list is ready.
    pub fn rows(&self) -> Vec<Row<'_>> {
        match &self.list {
            Load::Ready(list) => arrange(list, self.sort, self.tree, &self.filter),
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

    /// Opens the detail of the highlighted process. `false` when there is none.
    pub fn open_detail(&mut self) -> bool {
        let rows = self.rows();
        let opened = rows
            .get(self.selected_index(rows.len()))
            .map(|row| Detail::open(row.usage));
        self.detail = opened;
        self.detail.is_some()
    }

    /// Opens the menu of signals for the highlighted process. `false` when there is none.
    pub fn open_menu(&mut self) -> bool {
        self.open_menu_for(self.highlighted_target())
    }

    /// Opens the menu of nicenesses for the highlighted process. `false` when there is none.
    pub fn open_nice_menu(&mut self) -> bool {
        self.open_nice_menu_for(self.highlighted_target())
    }

    /// Opens the menu of signals for `target`, a process chosen elsewhere (the cgroup
    /// tree). `false` when there is none.
    pub fn open_menu_for(&mut self, target: Option<Target>) -> bool {
        self.menu = target.map(SignalMenu::new);
        self.menu.is_some()
    }

    /// Opens the menu of nicenesses for `target`. `false` when there is none.
    pub fn open_nice_menu_for(&mut self, target: Option<Target>) -> bool {
        self.nice_menu = target.map(NiceMenu::new);
        self.nice_menu.is_some()
    }

    /// Opens the detail of `usage`, a process chosen elsewhere.
    pub fn open_detail_of(&mut self, usage: &ProcessUsage) {
        self.detail = Some(Detail::open(usage));
    }

    /// Whether a menu has the keyboard.
    pub fn menu_open(&self) -> bool {
        self.menu.is_some() || self.nice_menu.is_some()
    }

    /// Forgets what came of the last signal or niceness change.
    pub fn forget_outcomes(&mut self) {
        self.outcome = None;
        self.nice_outcome = None;
    }

    fn highlighted_target(&self) -> Option<Target> {
        let rows = self.rows();
        let row = rows.get(self.selected_index(rows.len()))?;
        Some(Target::of(row.usage))
    }

    /// Takes a new reading, feeding the open detail with it.
    pub fn receive(&mut self, result: Result<Vec<ProcessUsage>, String>) {
        self.list = match result {
            Ok(list) => {
                if let Some(detail) = &mut self.detail {
                    detail.observe(&list);
                }
                Load::Ready(list)
            }
            Err(reason) => Load::Failed(reason),
        };
    }
}

/// Whether the process holds `needle` (already lowercase) in its pid, name, command,
/// user or unit.
pub(crate) fn matches(usage: &ProcessUsage, needle: &str) -> bool {
    let process = &usage.process;
    let unit = process.unit.as_deref().unwrap_or_default();
    [process.command.as_str(), &process.name, &process.user, unit]
        .iter()
        .any(|field| field.to_lowercase().contains(needle))
        || process.pid.to_string().contains(needle)
}

/// A process to show, and how deep it sits in the tree (always 0 when flat).
#[derive(Debug, PartialEq)]
pub struct Row<'a> {
    pub usage: &'a ProcessUsage,
    pub depth: usize,
}

/// The processes that match `filter` (ignoring case) in display order. In a tree every
/// process follows its parent, with the siblings sorted by `sort`; a process whose
/// parent is not shown is a root.
pub fn arrange<'a>(
    list: &'a [ProcessUsage],
    sort: ProcSort,
    tree: bool,
    filter: &str,
) -> Vec<Row<'a>> {
    let needle = filter.to_lowercase();
    let mut sorted: Vec<&ProcessUsage> = list.iter().filter(|u| matches(u, &needle)).collect();
    sorted.sort_by(|a, b| compare(a, b, sort).then(a.process.pid.cmp(&b.process.pid)));
    if !tree {
        return sorted
            .into_iter()
            .map(|usage| Row { usage, depth: 0 })
            .collect();
    }
    let listed: HashSet<u32> = sorted.iter().map(|u| u.process.pid).collect();
    let mut children: HashMap<u32, Vec<&ProcessUsage>> = HashMap::new();
    let mut roots = Vec::new();
    for usage in sorted {
        let parent = usage.process.parent;
        if parent != usage.process.pid && listed.contains(&parent) {
            children.entry(parent).or_default().push(usage);
        } else {
            roots.push(usage);
        }
    }
    let mut rows = Vec::with_capacity(list.len());
    let mut stack: Vec<(&ProcessUsage, usize)> = roots.into_iter().rev().map(|u| (u, 0)).collect();
    while let Some((usage, depth)) = stack.pop() {
        rows.push(Row { usage, depth });
        let kids = children.remove(&usage.process.pid).unwrap_or_default();
        stack.extend(kids.into_iter().rev().map(|kid| (kid, depth + 1)));
    }
    rows
}

fn compare(a: &ProcessUsage, b: &ProcessUsage, sort: ProcSort) -> Ordering {
    match sort {
        ProcSort::Cpu => cpu(b).total_cmp(&cpu(a)),
        ProcSort::Memory => b.process.resident_bytes.cmp(&a.process.resident_bytes),
        ProcSort::Io => io(b).total_cmp(&io(a)),
        ProcSort::Pid => Ordering::Equal,
        ProcSort::Name => a.process.name.cmp(&b.process.name),
    }
}

fn io(usage: &ProcessUsage) -> f64 {
    usage.io_rate.map_or(0.0, |rate| rate.total())
}

fn cpu(usage: &ProcessUsage) -> f64 {
    usage.cpu_percent.unwrap_or(0.0)
}

/// How many processes and threads there are, and how many are running right now.
pub fn totals(list: &[ProcessUsage]) -> (usize, u64, usize) {
    let threads = list.iter().map(|u| u64::from(u.process.threads)).sum();
    let running = list.iter().filter(|u| u.process.state == 'R').count();
    (list.len(), threads, running)
}

#[cfg(test)]
mod selection_tests;
#[cfg(test)]
mod tests;
