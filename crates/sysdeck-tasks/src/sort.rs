//! The order of the service list.

use std::cmp::Ordering;

use sysdeck_core::usage::UnitUsage;

/// What the list is sorted by. Every key puts the biggest value first, except `Name`,
/// which goes from A to Z.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    #[default]
    Cpu,
    Memory,
    Tasks,
    Io,
    Name,
}

impl SortKey {
    pub const ALL: [SortKey; 5] = [
        SortKey::Cpu,
        SortKey::Memory,
        SortKey::Tasks,
        SortKey::Io,
        SortKey::Name,
    ];

    /// The next key, wrapping around after the last.
    pub fn next(self) -> SortKey {
        let at = Self::ALL.iter().position(|k| *k == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

/// Bytes read plus written; `None` when systemd accounts for neither.
pub fn io_total(unit: &UnitUsage) -> Option<u64> {
    match (unit.io_read_bytes, unit.io_write_bytes) {
        (None, None) => None,
        (read, write) => Some(read.unwrap_or(0).saturating_add(write.unwrap_or(0))),
    }
}

/// Sorts in place. Services without a value for the key go last; ties go by name.
pub fn sort(units: &mut [UnitUsage], key: SortKey) {
    units.sort_by(|a, b| order(a, b, key));
}

/// How two units compare under `key`, ties going by name.
pub fn order(a: &UnitUsage, b: &UnitUsage, key: SortKey) -> Ordering {
    compare(a, b, key).then_with(|| a.name.cmp(&b.name))
}

fn compare(a: &UnitUsage, b: &UnitUsage, key: SortKey) -> Ordering {
    match key {
        SortKey::Cpu => biggest_first(a.cpu_percent, b.cpu_percent, |x, y| x.total_cmp(y)),
        SortKey::Memory => biggest_first(a.memory_bytes, b.memory_bytes, u64::cmp),
        SortKey::Tasks => biggest_first(a.tasks, b.tasks, u64::cmp),
        SortKey::Io => biggest_first(io_total(a), io_total(b), u64::cmp),
        SortKey::Name => Ordering::Equal,
    }
}

fn biggest_first<T: Copy>(
    a: Option<T>,
    b: Option<T>,
    cmp: impl Fn(&T, &T) -> Ordering,
) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => cmp(&y, &x),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

#[cfg(test)]
mod tests;
