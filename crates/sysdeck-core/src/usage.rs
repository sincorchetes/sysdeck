//! Resource usage of systemd units, from systemd's accounting properties.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use crate::limit::Limits;

/// Accounting values of one running service. A value is `None` when systemd does not
/// account for it (it reports `u64::MAX` then).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UnitUsage {
    pub name: String,
    /// The unit's cgroup, such as `/system.slice/sshd.service`; empty when systemd does
    /// not say. A cgroup lies inside its parent's, which is how the tree is built.
    pub cgroup: String,
    /// Whether the unit belongs to the user's own systemd, not the system's. An action on
    /// it goes to that systemd, over the session bus.
    pub user: bool,
    /// What the unit is limited to now.
    pub limits: Limits,
    pub cpu_nsec: Option<u64>,
    /// CPU use since the previous sample, where 100 is one full core. Filled by
    /// [`CpuSampler`]; `None` until a second sample exists.
    pub cpu_percent: Option<f64>,
    pub memory_bytes: Option<u64>,
    pub tasks: Option<u64>,
    pub io_read_bytes: Option<u64>,
    pub io_write_bytes: Option<u64>,
}

/// Turns systemd's "not accounted" marker into `None`.
pub fn accounted(raw: u64) -> Option<u64> {
    (raw != u64::MAX).then_some(raw)
}

/// Derives CPU percentages from the cumulative `CPUUsageNSec` of successive samples.
#[derive(Debug, Default)]
pub struct CpuSampler {
    last: Option<(Instant, HashMap<String, u64>)>,
}

impl CpuSampler {
    /// Fills `cpu_percent` of every unit from the difference with the previous call.
    pub fn fill(&mut self, units: &mut [UnitUsage], now: Instant) {
        let elapsed = self
            .last
            .as_ref()
            .map_or(Duration::ZERO, |(at, _)| now.saturating_duration_since(*at));
        for unit in units.iter_mut() {
            let before = self.last.as_ref().and_then(|(_, m)| m.get(identity(unit)));
            unit.cpu_percent = match (unit.cpu_nsec, before) {
                (Some(cur), Some(&prev)) if !elapsed.is_zero() => {
                    Some(cur.saturating_sub(prev) as f64 / elapsed.as_nanos() as f64 * 100.0)
                }
                _ => None,
            };
        }
        let totals = units
            .iter()
            .filter_map(|u| Some((identity(u).to_owned(), u.cpu_nsec?)))
            .collect();
        self.last = Some((now, totals));
    }
}

/// What tells one unit from another: the cgroup, since the user's systemd and the
/// system's both have a `dbus.service`; the name when there is none.
fn identity(unit: &UnitUsage) -> &str {
    if unit.cgroup.is_empty() {
        &unit.name
    } else {
        &unit.cgroup
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(name: &str, cpu_nsec: Option<u64>) -> UnitUsage {
        UnitUsage {
            name: name.into(),
            cpu_nsec,
            ..UnitUsage::default()
        }
    }

    #[test]
    fn the_unset_marker_is_not_a_value() {
        assert_eq!(accounted(u64::MAX), None);
        assert_eq!(accounted(0), Some(0));
        assert_eq!(accounted(u64::MAX - 1), Some(u64::MAX - 1));
    }

    #[test]
    fn the_first_sample_has_no_percentage() {
        let mut units = [unit("a.service", Some(5))];
        CpuSampler::default().fill(&mut units, Instant::now());
        assert_eq!(units[0].cpu_percent, None);
    }

    #[test]
    fn half_a_second_of_cpu_in_a_second_is_fifty_percent() {
        let t0 = Instant::now();
        let mut sampler = CpuSampler::default();
        sampler.fill(&mut [unit("a.service", Some(1_000_000_000))], t0);
        let mut units = [unit("a.service", Some(1_500_000_000))];
        sampler.fill(&mut units, t0 + Duration::from_secs(1));
        assert_eq!(units[0].cpu_percent, Some(50.0));
    }

    #[test]
    fn a_unit_new_since_the_last_sample_has_no_percentage() {
        let t0 = Instant::now();
        let mut sampler = CpuSampler::default();
        sampler.fill(&mut [unit("a.service", Some(1))], t0);
        let mut units = [unit("b.service", Some(9))];
        sampler.fill(&mut units, t0 + Duration::from_secs(1));
        assert_eq!(units[0].cpu_percent, None);
    }

    #[test]
    fn a_restarted_unit_whose_counter_dropped_reads_zero() {
        let t0 = Instant::now();
        let mut sampler = CpuSampler::default();
        sampler.fill(&mut [unit("a.service", Some(900))], t0);
        let mut units = [unit("a.service", Some(100))];
        sampler.fill(&mut units, t0 + Duration::from_secs(1));
        assert_eq!(units[0].cpu_percent, Some(0.0));
    }

    #[test]
    fn units_with_the_same_name_in_different_cgroups_are_told_apart() {
        let in_cgroup = |cgroup: &str, cpu: u64| UnitUsage {
            cgroup: cgroup.into(),
            ..unit("dbus.service", Some(cpu))
        };
        let t0 = Instant::now();
        let mut sampler = CpuSampler::default();
        sampler.fill(
            &mut [
                in_cgroup("/system.slice/dbus.service", 0),
                in_cgroup("/user.slice/dbus.service", 5_000_000_000),
            ],
            t0,
        );
        let mut units = [
            in_cgroup("/system.slice/dbus.service", 1_000_000_000),
            in_cgroup("/user.slice/dbus.service", 5_500_000_000),
        ];
        sampler.fill(&mut units, t0 + Duration::from_secs(1));
        assert_eq!(units[0].cpu_percent, Some(100.0));
        assert_eq!(units[1].cpu_percent, Some(50.0));
    }

    #[test]
    fn an_unaccounted_unit_has_no_percentage() {
        let t0 = Instant::now();
        let mut sampler = CpuSampler::default();
        sampler.fill(&mut [unit("a.service", None)], t0);
        let mut units = [unit("a.service", None)];
        sampler.fill(&mut units, t0 + Duration::from_secs(1));
        assert_eq!(units[0].cpu_percent, None);
    }

    #[test]
    fn samples_taken_at_the_same_instant_give_no_percentage() {
        let t0 = Instant::now();
        let mut sampler = CpuSampler::default();
        sampler.fill(&mut [unit("a.service", Some(1))], t0);
        let mut units = [unit("a.service", Some(2))];
        sampler.fill(&mut units, t0);
        assert_eq!(units[0].cpu_percent, None);
    }
}
