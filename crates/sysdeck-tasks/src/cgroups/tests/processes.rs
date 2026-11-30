use super::*;

#[test]
fn a_process_hangs_from_its_cgroup_before_the_cgroups_inside_it() {
    let units = vec![
        unit("user.slice", "/user.slice", 100),
        unit("session-2.scope", "/user.slice/session-2.scope", 5),
    ];
    let processes = [
        process(30, "slow", "/user.slice/session-2.scope", 1.0),
        process(20, "bash", "/user.slice", 1.0),
    ];

    assert_eq!(
        arranged(&units, &processes, SortKey::Memory),
        names(&[
            ("user.slice", 0),
            ("pid 20", 1),
            ("session-2.scope", 1),
            ("pid 30", 2),
        ])
    );
}

#[test]
fn the_processes_of_a_cgroup_go_by_the_key_and_then_by_pid() {
    let units = vec![unit("a.slice", "/a.slice", 1)];
    let processes = [
        process(13, "c", "/a.slice", 10.0),
        process(11, "b", "/a.slice", 50.0),
        process(12, "a", "/a.slice", 10.0),
    ];

    let order = |key| {
        arranged(&units, &processes, key)
            .into_iter()
            .skip(1)
            .map(|(label, _)| label)
            .collect::<Vec<_>>()
    };

    assert_eq!(
        order(SortKey::Cpu),
        ["pid 11", "pid 12", "pid 13"],
        "ties by pid"
    );
    assert_eq!(order(SortKey::Memory), ["pid 13", "pid 12", "pid 11"]);
    assert_eq!(order(SortKey::Name), ["pid 12", "pid 11", "pid 13"]);
    assert_eq!(order(SortKey::Io), ["pid 11", "pid 12", "pid 13"]);
}

#[test]
fn a_process_without_a_listed_cgroup_sits_under_the_nearest_one_that_is_or_after_the_tree() {
    let units = vec![unit("user.slice", "/user.slice", 1)];
    let processes = [
        process(5, "deep", "/user.slice/not-listed.slice/x.scope", 0.0),
        process(6, "other", "/elsewhere/y.service", 0.0),
    ];

    assert_eq!(
        arranged(&units, &processes, SortKey::Name),
        names(&[("user.slice", 0), ("pid 5", 1), ("pid 6", 0)])
    );
}

#[test]
fn the_root_cgroup_takes_the_processes_that_have_none_of_their_own() {
    let units = vec![unit("-.slice", "/", 1)];
    let processes = [process(9, "init-ish", "/", 0.0)];

    assert_eq!(
        arranged(&units, &processes, SortKey::Name),
        names(&[("-.slice", 0), ("pid 9", 1)])
    );
}

#[test]
fn the_kernels_threads_and_processes_of_unknown_cgroup_are_left_out() {
    let units = vec![unit("-.slice", "/", 1)];
    let kthreadd = process(2, "kthreadd", "/", 0.0);
    let kernel = ProcessUsage {
        process: RawProcess {
            parent: 2,
            ..process(77, "kworker", "/", 0.0).process
        },
        ..process(77, "kworker", "/", 0.0)
    };
    let unknown = process(8, "hidden", "", 0.0);
    let processes = [kthreadd, kernel, unknown, process(9, "real", "/", 0.0)];

    assert_eq!(
        arranged(&units, &processes, SortKey::Name),
        names(&[("-.slice", 0), ("pid 9", 1)])
    );
    assert_eq!(placeable(&processes), 1);
}

#[test]
fn nothing_is_shown_inside_a_folded_cgroup_not_even_its_processes() {
    let units = vec![unit("a.slice", "/a.slice", 1)];
    let processes = [process(4, "p", "/a.slice", 0.0)];
    let folded = HashSet::from(["/a.slice".to_owned()]);

    let rows = arrange(&units, &processes, SortKey::Name, &folded);

    assert_eq!(rows.len(), 1);
    assert!(rows[0].has_children);
}

#[test]
fn a_cgroup_with_only_processes_inside_has_children() {
    let units = vec![unit("a.service", "/a.service", 1)];
    let processes = [process(4, "p", "/a.service", 0.0)];

    let with = arrange(&units, &processes, SortKey::Name, &HashSet::new());
    let without = arrange(&units, &[], SortKey::Name, &HashSet::new());

    assert!(with[0].has_children);
    assert!(!without[0].has_children);
}

#[test]
fn only_the_cgroups_are_shown_when_the_processes_are_turned_off() {
    let mut view = ready(vec![unit("a.service", "/a.service", 1)]);
    let processes = [process(4, "p", "/a.service", 0.0)];
    assert_eq!(view.rows(&processes).len(), 2);

    view.toggle_processes();

    assert_eq!(view.rows(&processes).len(), 1);
    assert!(
        !view.rows(&processes)[0].has_children,
        "nothing to fold then"
    );
    view.toggle_processes();
    assert_eq!(view.rows(&processes).len(), 2);
}

#[test]
fn the_processes_that_can_be_placed_are_listed_from_a_list_that_is_ready() {
    let list = Load::Ready(vec![process(4, "p", "/a", 0.0)]);
    assert_eq!(listed(&list).len(), 1);
    for not_ready in [Load::Idle, Load::Loading, Load::Failed("x".into())] {
        assert!(listed(&not_ready).is_empty());
    }
}
