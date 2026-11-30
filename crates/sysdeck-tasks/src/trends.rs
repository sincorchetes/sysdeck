//! What each cgroup's CPU was at the readings so far, kept to draw its trend next to its
//! number. Nothing else keeps this: systemd only says what the CPU is now.

use std::collections::{HashMap, HashSet};

use sysdeck_core::usage::UnitUsage;

use crate::{cgroup_job::CgroupReading, history::History};

#[derive(Debug, Default)]
pub struct Trends {
    by_cgroup: HashMap<String, History>,
}

impl Trends {
    /// Adds a reading: the CPU of each cgroup that has one, and forgets the cgroups that
    /// are gone, so a unit that stops does not keep its place for ever.
    pub fn remember(&mut self, reading: &CgroupReading) {
        let present: HashSet<&str> = reading.units.iter().map(|u| u.cgroup.as_str()).collect();
        self.by_cgroup
            .retain(|cgroup, _| present.contains(cgroup.as_str()));
        for unit in &reading.units {
            if let Some(cpu) = unit.cpu_percent {
                self.by_cgroup
                    .entry(unit.cgroup.clone())
                    .or_default()
                    .push(cpu);
            }
        }
    }

    /// The CPU of `unit` at each reading, oldest first; none for a unit not seen yet or
    /// whose CPU systemd does not account for.
    pub fn of(&self, unit: &UnitUsage) -> &[f64] {
        self.by_cgroup
            .get(unit.cgroup.as_str())
            .map_or(&[], History::values)
    }
}

#[cfg(test)]
mod tests;
