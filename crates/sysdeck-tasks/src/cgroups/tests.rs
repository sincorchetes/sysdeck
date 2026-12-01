use sysdeck_core::host::process::RawProcess;

use super::*;

fn unit(name: &str, cgroup: &str, memory: u64) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        cgroup: cgroup.into(),
        memory_bytes: Some(memory),
        ..UnitUsage::default()
    }
}

fn process(pid: u32, name: &str, cgroup: &str, cpu: f64) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            parent: 1,
            name: name.into(),
            cgroup: cgroup.into(),
            resident_bytes: u64::from(pid),
            threads: 1,
            ..RawProcess::default()
        },
        cpu_percent: Some(cpu),
    }
}

/// A small machine: two slices, a service in each, and a scope inside the user's.
fn machine() -> Vec<UnitUsage> {
    vec![
        unit(
            "session-2.scope",
            "/user.slice/user-1000.slice/session-2.scope",
            5,
        ),
        unit("sshd.service", "/system.slice/sshd.service", 20),
        unit("user.slice", "/user.slice", 100),
        unit("system.slice", "/system.slice", 300),
        unit("user-1000.slice", "/user.slice/user-1000.slice", 90),
        unit("nginx.service", "/system.slice/nginx.service", 40),
    ]
}

fn label(row: &Row) -> String {
    match row.item {
        Item::Unit(unit) => unit.name.clone(),
        Item::Process(usage) => format!("pid {}", usage.process.pid),
    }
}

fn shown(rows: &[Row]) -> Vec<(String, usize)> {
    rows.iter().map(|r| (label(r), r.depth)).collect()
}

fn tree(rows: Vec<Row>) -> Vec<(String, usize)> {
    shown(&rows)
}

fn names(list: &[(&str, usize)]) -> Vec<(String, usize)> {
    list.iter().map(|(n, d)| ((*n).to_owned(), *d)).collect()
}

fn arranged(units: &[UnitUsage], processes: &[ProcessUsage], key: SortKey) -> Vec<(String, usize)> {
    tree(arrange(units, processes, key, &HashSet::new()))
}

fn ready(units: Vec<UnitUsage>) -> CgroupView {
    CgroupView {
        list: Load::Ready(CgroupReading {
            units,
            user_manager: true,
        }),
        sort: SortKey::Memory,
        ..CgroupView::default()
    }
}

#[test]
fn every_cgroup_follows_its_parent_and_the_siblings_go_by_the_key() {
    assert_eq!(
        arranged(&machine(), &[], SortKey::Memory),
        names(&[
            ("system.slice", 0),
            ("nginx.service", 1),
            ("sshd.service", 1),
            ("user.slice", 0),
            ("user-1000.slice", 1),
            ("session-2.scope", 2),
        ])
    );
}

#[test]
fn by_name_the_siblings_go_from_a_to_z() {
    let got = arranged(&machine(), &[], SortKey::Name);

    assert_eq!(
        got[..3],
        names(&[
            ("system.slice", 0),
            ("nginx.service", 1),
            ("sshd.service", 1)
        ])
    );
}

#[test]
fn only_a_cgroup_with_others_inside_has_children() {
    let units = machine();

    let rows = arrange(&units, &[], SortKey::Memory, &HashSet::new());

    let with: Vec<_> = rows.iter().filter(|r| r.has_children).map(label).collect();
    assert_eq!(with, ["system.slice", "user.slice", "user-1000.slice"]);
}

#[test]
fn nothing_is_shown_inside_a_folded_cgroup() {
    let units = machine();
    let folded = HashSet::from(["/user.slice".to_owned()]);

    let rows = arrange(&units, &[], SortKey::Memory, &folded);

    assert_eq!(rows.len(), 4);
    assert_eq!(label(&rows[3]), "user.slice");
    assert!(
        rows[3].has_children,
        "it still says it has something inside"
    );
}

#[test]
fn a_cgroup_without_a_listed_parent_sits_under_the_nearest_ancestor_that_is_listed() {
    let units = vec![
        unit("user.slice", "/user.slice", 1),
        // user-1000.slice is not listed.
        unit(
            "session-2.scope",
            "/user.slice/user-1000.slice/session-2.scope",
            1,
        ),
        unit("lonely.service", "/elsewhere/lonely.service", 1),
    ];

    assert_eq!(
        arranged(&units, &[], SortKey::Name),
        names(&[
            ("lonely.service", 0),
            ("user.slice", 0),
            ("session-2.scope", 1)
        ])
    );
}

#[test]
fn the_root_slice_holds_everything_when_it_is_listed() {
    let units = vec![
        unit("system.slice", "/system.slice", 1),
        unit("-.slice", "/", 9),
    ];

    assert_eq!(
        arranged(&units, &[], SortKey::Name),
        names(&[("-.slice", 0), ("system.slice", 1)])
    );
}

#[test]
fn a_cgroup_listed_twice_is_shown_once() {
    let units = vec![
        unit("a.slice", "/a.slice", 1),
        unit("also-a.slice", "/a.slice", 2),
    ];

    assert_eq!(
        arranged(&units, &[], SortKey::Name),
        names(&[("a.slice", 0)])
    );
}

mod processes;
mod view;
