use sysdeck_core::host::process::RawProcess;

use super::*;

fn usage(pid: u32, parent: u32, name: &str, cpu: Option<f64>, rss: u64) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            parent,
            name: name.into(),
            resident_bytes: rss,
            threads: 2,
            state: if pid == 1 { 'R' } else { 'S' },
            ..RawProcess::default()
        },
        cpu_percent: cpu,
    }
}

fn pids(rows: &[Row]) -> Vec<u32> {
    rows.iter().map(|r| r.usage.process.pid).collect()
}

fn sample() -> Vec<ProcessUsage> {
    vec![
        usage(1, 0, "init", Some(1.0), 10),
        usage(20, 1, "b", Some(50.0), 5),
        usage(30, 1, "a", None, 99),
        usage(21, 20, "c", Some(7.0), 1),
    ]
}

#[test]
fn flat_rows_follow_the_sort_key_and_ties_go_by_pid() {
    let list = sample();
    assert_eq!(
        pids(&arrange(&list, ProcSort::Cpu, false, "")),
        [20, 21, 1, 30]
    );
    assert_eq!(
        pids(&arrange(&list, ProcSort::Memory, false, "")),
        [30, 1, 20, 21]
    );
    assert_eq!(
        pids(&arrange(&list, ProcSort::Pid, false, "")),
        [1, 20, 21, 30]
    );
    assert_eq!(
        pids(&arrange(&list, ProcSort::Name, false, "")),
        [30, 20, 21, 1]
    );
    assert!(
        arrange(&list, ProcSort::Cpu, false, "")
            .iter()
            .all(|r| r.depth == 0)
    );
}

#[test]
fn a_tree_puts_children_after_their_parent_sorted_among_siblings() {
    let list = sample();
    let rows = arrange(&list, ProcSort::Cpu, true, "");
    assert_eq!(pids(&rows), [1, 20, 21, 30]);
    let depths: Vec<usize> = rows.iter().map(|r| r.depth).collect();
    assert_eq!(depths, [0, 1, 2, 1]);
}

#[test]
fn siblings_of_a_tree_follow_the_sort_key() {
    let list = sample();
    assert_eq!(
        pids(&arrange(&list, ProcSort::Pid, true, "")),
        [1, 20, 21, 30]
    );
    assert_eq!(
        pids(&arrange(&list, ProcSort::Name, true, "")),
        [1, 30, 20, 21]
    );
}

#[test]
fn a_process_whose_parent_is_not_listed_is_a_root() {
    let list = vec![usage(5, 999, "x", None, 0), usage(6, 5, "y", None, 0)];
    let rows = arrange(&list, ProcSort::Pid, true, "");
    assert_eq!(pids(&rows), [5, 6]);
    assert_eq!((rows[0].depth, rows[1].depth), (0, 1));
}

#[test]
fn a_process_that_is_its_own_parent_does_not_loop() {
    let list = vec![usage(1, 1, "init", None, 0)];
    assert_eq!(pids(&arrange(&list, ProcSort::Cpu, true, "")), [1]);
}

#[test]
fn the_sort_key_wraps_around() {
    let mut key = ProcSort::Cpu;
    for want in [
        ProcSort::Memory,
        ProcSort::Io,
        ProcSort::Pid,
        ProcSort::Name,
        ProcSort::Cpu,
    ] {
        key = key.next();
        assert_eq!(key, want);
    }
}

#[test]
fn totals_count_processes_threads_and_the_running_ones() {
    assert_eq!(totals(&sample()), (4, 8, 1));
    assert_eq!(totals(&[]), (0, 0, 0));
}

fn named(pid: u32, name: &str, command: &str, user: &str, unit: Option<&str>) -> ProcessUsage {
    let mut usage = usage(pid, 0, name, None, 0);
    usage.process.command = command.into();
    usage.process.user = user.into();
    usage.process.unit = unit.map(Into::into);
    usage
}

#[test]
fn the_filter_matches_pid_name_command_user_and_unit_ignoring_case() {
    let list = vec![
        named(101, "alpha", "/bin/alpha --Flag", "root", None),
        named(202, "beta", "beta", "Postgres", Some("db.service")),
        named(303, "gamma", "gamma", "ann", Some("SSHD.service")),
    ];
    for (filter, want) in [
        ("", vec![101, 202, 303]),
        ("alp", vec![101]),
        ("--flag", vec![101]),
        ("POSTGRES", vec![202]),
        ("sshd", vec![303]),
        ("db.serv", vec![202]),
        ("30", vec![303]),
        ("nothing", vec![]),
    ] {
        let rows = arrange(&list, ProcSort::Pid, false, filter);
        assert_eq!(pids(&rows), want, "{filter:?}");
    }
}

#[test]
fn a_filtered_tree_makes_the_children_of_a_hidden_parent_roots() {
    let list = vec![
        usage(1, 0, "init", None, 0),
        usage(2, 1, "web", None, 0),
        usage(3, 2, "web-worker", None, 0),
    ];
    let rows = arrange(&list, ProcSort::Pid, true, "web");
    assert_eq!(pids(&rows), [2, 3]);
    assert_eq!((rows[0].depth, rows[1].depth), (0, 1));
    let rows = arrange(&list, ProcSort::Pid, true, "worker");
    assert_eq!((pids(&rows), rows[0].depth), (vec![3], 0));
}

#[test]
fn sorting_by_io_puts_the_process_moving_the_most_data_first_and_the_unknown_last() {
    use sysdeck_core::host::process::IoRate;

    let moving = |pid, read, write| ProcessUsage {
        io_rate: Some(IoRate { read, write }),
        ..usage(pid, 0, "p", None, 0)
    };
    let list = vec![
        usage(1, 0, "unknown", None, 0),
        moving(2, 10.0, 0.0),
        moving(3, 5.0, 50.0),
        moving(4, 0.0, 20.0),
    ];

    assert_eq!(pids(&arrange(&list, ProcSort::Io, false, "")), [3, 4, 2, 1]);
}
