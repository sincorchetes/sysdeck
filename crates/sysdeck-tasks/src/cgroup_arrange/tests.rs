//! Leaving out what is doing nothing.

use sysdeck_core::{host::process::RawProcess, rates::Rates};

use super::*;

fn unit(name: &str, cgroup: &str, cpu: Option<f64>, rates: Rates) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        cgroup: cgroup.into(),
        cpu_percent: cpu,
        rates,
        ..UnitUsage::default()
    }
}

fn idle(name: &str, cgroup: &str) -> UnitUsage {
    unit(name, cgroup, Some(0.0), Rates::default())
}

fn running(name: &str, cgroup: &str, cpu: f64) -> UnitUsage {
    unit(name, cgroup, Some(cpu), Rates::default())
}

fn process(pid: u32, cgroup: &str, cpu: f64) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            parent: 1,
            name: format!("p{pid}"),
            cgroup: cgroup.into(),
            ..RawProcess::default()
        },
        cpu_percent: Some(cpu),
    }
}

fn shown(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| match row.item {
            Item::Unit(unit) => unit.name.clone(),
            Item::Process(usage) => format!("pid {}", usage.process.pid),
        })
        .collect()
}

fn active_only(units: &[UnitUsage], processes: &[ProcessUsage]) -> Vec<String> {
    let rows = arrange_with(units, processes, SortKey::Name, &HashSet::new(), true, "");
    shown(&rows)
}

#[test]
fn without_the_filter_everything_is_shown() {
    let units = [
        idle("a.slice", "/a.slice"),
        idle("b.service", "/a.slice/b.service"),
    ];

    let rows = arrange_with(&units, &[], SortKey::Name, &HashSet::new(), false, "");

    assert_eq!(shown(&rows), ["a.slice", "b.service"]);
}

#[test]
fn a_unit_that_uses_cpu_stays_and_one_that_does_nothing_goes() {
    let units = [
        running("busy.service", "/busy.service", 3.0),
        idle("idle.service", "/idle.service"),
    ];

    assert_eq!(active_only(&units, &[]), ["busy.service"]);
}

#[test]
fn the_cgroups_above_an_active_one_stay_however_quiet_they_are() {
    let units = [
        idle("system.slice", "/system.slice"),
        idle("nginx.slice", "/system.slice/nginx.slice"),
        running(
            "nginx.service",
            "/system.slice/nginx.slice/nginx.service",
            9.0,
        ),
        idle("sshd.service", "/system.slice/sshd.service"),
    ];

    assert_eq!(
        active_only(&units, &[]),
        ["system.slice", "nginx.slice", "nginx.service"]
    );
}

#[test]
fn moving_data_over_the_disk_or_the_network_is_being_active() {
    let rates = |io: f64, net: f64| Rates {
        io_read: Some(io),
        io_write: Some(0.0),
        net_in: Some(net),
        net_out: Some(0.0),
    };
    let units = [
        unit(
            "writes.service",
            "/writes.service",
            Some(0.0),
            rates(5000.0, 0.0),
        ),
        unit(
            "talks.service",
            "/talks.service",
            Some(0.0),
            rates(0.0, 5000.0),
        ),
        unit(
            "quiet.service",
            "/quiet.service",
            Some(0.0),
            rates(100.0, 100.0),
        ),
    ];

    assert_eq!(
        active_only(&units, &[]),
        ["talks.service", "writes.service"]
    );
}

#[test]
fn a_unit_with_no_figures_yet_is_not_active() {
    let units = [unit("new.service", "/new.service", None, Rates::default())];

    assert!(active_only(&units, &[]).is_empty());
}

#[test]
fn a_cpu_that_shows_as_zero_is_not_active() {
    let units = [
        running("almost.service", "/almost.service", 0.049),
        running("barely.service", "/barely.service", 0.05),
    ];

    assert_eq!(active_only(&units, &[]), ["barely.service"]);
}

#[test]
fn an_active_process_keeps_its_cgroup_and_the_ones_above_and_shows_itself() {
    let units = [
        idle("user.slice", "/user.slice"),
        idle("app.scope", "/user.slice/app.scope"),
    ];
    let processes = [
        process(7, "/user.slice/app.scope", 12.0),
        process(8, "/user.slice/app.scope", 0.0),
    ];

    assert_eq!(
        active_only(&units, &processes),
        ["user.slice", "app.scope", "pid 7"],
        "the idle process of the same cgroup is left out"
    );
}

#[test]
fn a_cgroup_whose_processes_are_all_idle_is_left_out_with_them() {
    let units = [idle("app.scope", "/app.scope")];
    let processes = [process(8, "/app.scope", 0.0)];

    assert!(active_only(&units, &processes).is_empty());
}

#[test]
fn an_active_process_without_a_listed_cgroup_is_shown_at_the_top() {
    let units = [idle("a.slice", "/a.slice")];
    let processes = [
        process(5, "/elsewhere/x.service", 4.0),
        process(6, "/elsewhere/y.service", 0.0),
    ];

    assert_eq!(active_only(&units, &processes), ["pid 5"]);
}

#[test]
fn what_is_left_still_says_whether_a_cgroup_has_something_inside() {
    let units = [
        running("busy.slice", "/busy.slice", 5.0),
        idle("idle.service", "/busy.slice/idle.service"),
    ];

    let rows = arrange_with(&units, &[], SortKey::Name, &HashSet::new(), true, "");

    assert_eq!(shown(&rows), ["busy.slice"]);
    assert!(
        !rows[0].has_children,
        "what was inside is not there to fold"
    );
}

#[test]
fn a_folded_cgroup_stays_folded_with_the_filter_on() {
    let units = [
        running("busy.slice", "/busy.slice", 5.0),
        running("busy.service", "/busy.slice/busy.service", 5.0),
    ];
    let folded = HashSet::from(["/busy.slice".to_owned()]);

    let rows = arrange_with(&units, &[], SortKey::Name, &folded, true, "");

    assert_eq!(shown(&rows), ["busy.slice"]);
    assert!(rows[0].has_children);
}

#[test]
fn the_siblings_that_are_left_keep_their_order() {
    let units = [
        running("a.service", "/a.service", 1.0),
        running("b.service", "/b.service", 9.0),
        idle("c.service", "/c.service"),
    ];

    let rows = arrange_with(&units, &[], SortKey::Cpu, &HashSet::new(), true, "");

    assert_eq!(shown(&rows), ["b.service", "a.service"]);
}
