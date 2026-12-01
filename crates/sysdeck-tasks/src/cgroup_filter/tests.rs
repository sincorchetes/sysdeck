//! Narrowing the tree by text.

use std::collections::HashSet;

use sysdeck_core::host::process::RawProcess;

use super::*;
use crate::{
    cgroup_arrange::arrange_with,
    cgroups::{Item, Row},
    sort::SortKey,
};

fn unit(name: &str, cgroup: &str) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        cgroup: cgroup.into(),
        ..UnitUsage::default()
    }
}

fn process(pid: u32, name: &str, cgroup: &str) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            parent: 1,
            name: name.into(),
            cgroup: cgroup.into(),
            ..RawProcess::default()
        },
        cpu_percent: Some(0.0),
    }
}

fn names(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| match row.item {
            Item::Unit(unit) => unit.name.clone(),
            Item::Process(usage) => format!("pid {}", usage.process.pid),
        })
        .collect()
}

fn filtered(units: &[UnitUsage], processes: &[ProcessUsage], filter: &str) -> Vec<String> {
    let rows = arrange_with(
        units,
        processes,
        SortKey::Name,
        &HashSet::new(),
        false,
        filter,
    );
    names(&rows)
}

fn machine() -> Vec<UnitUsage> {
    vec![
        unit("system.slice", "/system.slice"),
        unit("sshd.service", "/system.slice/sshd.service"),
        unit("cron.service", "/system.slice/cron.service"),
        unit("user.slice", "/user.slice"),
    ]
}

#[test]
fn a_match_stays_with_the_cgroups_above_it_and_nothing_else() {
    assert_eq!(
        filtered(&machine(), &[], "sshd"),
        ["system.slice", "sshd.service"]
    );
}

#[test]
fn the_case_does_not_matter() {
    assert_eq!(
        filtered(&machine(), &[], "SSHD"),
        ["system.slice", "sshd.service"]
    );
}

#[test]
fn a_cgroup_that_matches_keeps_everything_inside_it() {
    assert_eq!(
        filtered(&machine(), &[], "system"),
        ["system.slice", "cron.service", "sshd.service"]
    );
}

#[test]
fn the_path_matches_too() {
    let units = [unit("a.service", "/web/a.service"), unit("web", "/web")];

    assert_eq!(filtered(&units, &[], "web/a"), ["web", "a.service"]);
}

#[test]
fn a_matching_process_keeps_its_cgroup_chain_and_hides_its_siblings() {
    let processes = [
        process(10, "sshd", "/system.slice/sshd.service"),
        process(11, "other", "/system.slice/sshd.service"),
    ];

    assert_eq!(
        filtered(&machine(), &processes, "other"),
        ["system.slice", "sshd.service", "pid 11"]
    );
}

#[test]
fn a_matching_cgroup_keeps_all_its_processes() {
    let processes = [
        process(10, "a", "/system.slice/sshd.service"),
        process(11, "b", "/system.slice/sshd.service"),
    ];

    assert_eq!(
        filtered(&machine(), &processes, "sshd"),
        ["system.slice", "sshd.service", "pid 10", "pid 11"]
    );
}

#[test]
fn a_process_can_be_found_by_its_pid() {
    let processes = [process(4242, "x", "/user.slice")];

    assert_eq!(
        filtered(&machine(), &processes, "4242"),
        ["user.slice", "pid 4242"]
    );
}

#[test]
fn a_loose_process_that_does_not_match_is_left_out() {
    let processes = [process(7, "lonely", "/nowhere")];

    assert_eq!(filtered(&[], &processes, "zzz"), Vec::<String>::new());
    assert_eq!(filtered(&[], &processes, "lonely"), ["pid 7"]);
}

#[test]
fn nothing_matching_leaves_nothing() {
    assert!(filtered(&machine(), &[], "zzz").is_empty());
}

#[test]
fn an_empty_filter_shows_everything() {
    assert_eq!(filtered(&machine(), &[], "").len(), 4);
}
