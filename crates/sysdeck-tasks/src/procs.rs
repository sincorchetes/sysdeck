//! The process view's state, and how its rows are ordered (flat or as a tree).

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
};

use sysdeck_core::host::process::ProcessUsage;
use sysdeck_panel::Load;

/// What the process list is sorted by. Biggest first, except `Pid` and `Name`, which
/// go upwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcSort {
    #[default]
    Cpu,
    Memory,
    Pid,
    Name,
}

impl ProcSort {
    const ALL: [ProcSort; 4] = [
        ProcSort::Cpu,
        ProcSort::Memory,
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
}

impl Default for ProcessView {
    fn default() -> Self {
        Self {
            list: Load::Idle,
            sort: ProcSort::default(),
            tree: false,
            filter: String::new(),
            editing: false,
        }
    }
}

/// Whether the process holds `needle` (already lowercase) in its pid, name, command,
/// user or unit.
fn matches(usage: &ProcessUsage, needle: &str) -> bool {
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
        ProcSort::Pid => Ordering::Equal,
        ProcSort::Name => a.process.name.cmp(&b.process.name),
    }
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
mod tests;
