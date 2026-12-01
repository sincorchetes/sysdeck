//! Which processes the cgroup tree can show, and how the ones in a cgroup are ordered.

use std::cmp::Ordering;

use sysdeck_core::host::process::ProcessUsage;
use sysdeck_panel::Load;

use crate::sort::SortKey;

/// The kernel's own threads all descend from `kthreadd`, which is process 2.
const KTHREADD: u32 = 2;

/// The processes the panel has listed so far; none until the list is ready.
pub fn listed(list: &Load<Vec<ProcessUsage>>) -> &[ProcessUsage] {
    match list {
        Load::Ready(processes) => processes,
        _ => &[],
    }
}

/// How many processes the tree can place: those with a cgroup, without the kernel's.
pub fn placeable(processes: &[ProcessUsage]) -> usize {
    processes.iter().filter(|p| is_placeable(p)).count()
}

pub(crate) fn is_placeable(usage: &ProcessUsage) -> bool {
    let process = &usage.process;
    let kernel = process.pid == KTHREADD || process.parent == KTHREADD;
    !kernel && !process.cgroup.is_empty()
}

/// How two processes compare under `key`, ties going by pid. Biggest first, except by
/// name; the I/O of a process is not read, so that key leaves them as they are.
pub(crate) fn order_processes(a: &ProcessUsage, b: &ProcessUsage, key: SortKey) -> Ordering {
    let by_key = match key {
        SortKey::Cpu => {
            let cpu = |usage: &ProcessUsage| usage.cpu_percent.unwrap_or(0.0);
            cpu(b).total_cmp(&cpu(a))
        }
        SortKey::Memory => b.process.resident_bytes.cmp(&a.process.resident_bytes),
        SortKey::Tasks => b.process.threads.cmp(&a.process.threads),
        SortKey::Io | SortKey::Net => Ordering::Equal,
        SortKey::Name => a.process.name.cmp(&b.process.name),
    };
    by_key.then(a.process.pid.cmp(&b.process.pid))
}
