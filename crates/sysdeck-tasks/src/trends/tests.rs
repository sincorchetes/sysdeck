use super::*;
use crate::history::CAPACITY;

fn unit(cgroup: &str, cpu: Option<f64>) -> UnitUsage {
    UnitUsage {
        name: format!("{cgroup}.service"),
        cgroup: cgroup.into(),
        cpu_percent: cpu,
        ..UnitUsage::default()
    }
}

fn reading(units: Vec<UnitUsage>) -> CgroupReading {
    CgroupReading {
        units,
        user_manager: true,
    }
}

#[test]
fn each_reading_adds_the_cpu_of_each_cgroup_oldest_first() {
    let mut trends = Trends::default();

    trends.remember(&reading(vec![unit("/a", Some(1.0)), unit("/b", Some(9.0))]));
    trends.remember(&reading(vec![unit("/a", Some(2.0)), unit("/b", Some(8.0))]));

    assert_eq!(trends.of(&unit("/a", None)), [1.0, 2.0]);
    assert_eq!(trends.of(&unit("/b", None)), [9.0, 8.0]);
}

#[test]
fn a_cgroup_not_seen_yet_has_no_trend() {
    let trends = Trends::default();

    assert!(trends.of(&unit("/a", None)).is_empty());
}

#[test]
fn a_reading_without_a_cpu_adds_nothing() {
    let mut trends = Trends::default();

    trends.remember(&reading(vec![unit("/a", None)]));
    trends.remember(&reading(vec![unit("/a", Some(3.0))]));

    assert_eq!(trends.of(&unit("/a", None)), [3.0]);
}

#[test]
fn a_cgroup_that_is_gone_is_forgotten() {
    let mut trends = Trends::default();
    trends.remember(&reading(vec![unit("/a", Some(1.0)), unit("/b", Some(1.0))]));

    trends.remember(&reading(vec![unit("/b", Some(2.0))]));

    assert!(trends.of(&unit("/a", None)).is_empty());
    assert_eq!(trends.of(&unit("/b", None)), [1.0, 2.0]);
}

#[test]
fn units_with_the_same_name_in_different_cgroups_keep_their_own() {
    let mut trends = Trends::default();
    let in_cgroup = |cgroup: &str, cpu| UnitUsage {
        name: "dbus.service".into(),
        ..unit(cgroup, Some(cpu))
    };

    trends.remember(&reading(vec![
        in_cgroup("/system.slice/dbus.service", 1.0),
        in_cgroup("/user.slice/dbus.service", 5.0),
    ]));

    assert_eq!(
        trends.of(&in_cgroup("/system.slice/dbus.service", 0.0)),
        [1.0]
    );
    assert_eq!(
        trends.of(&in_cgroup("/user.slice/dbus.service", 0.0)),
        [5.0]
    );
}

#[test]
fn the_oldest_readings_are_dropped_past_the_capacity() {
    let mut trends = Trends::default();

    for n in 0..CAPACITY + 10 {
        trends.remember(&reading(vec![unit("/a", Some(n as f64))]));
    }

    let kept = trends.of(&unit("/a", None));
    assert_eq!(kept.len(), CAPACITY);
    assert_eq!(kept[0], 10.0);
}
