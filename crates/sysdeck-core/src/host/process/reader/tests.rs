use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

/// A fake `/proc` with a machine `stat` and the given processes (pid, name, uid).
fn fake_proc(processes: &[(u32, &str, u32)]) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "sysdeck-core-proc-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("stat"),
        "cpu  10 0 10 80 0 0 0 0 0 0\ncpu0 10 0 10 80 0 0 0 0 0 0\n",
    )
    .unwrap();
    for (pid, name, uid) in processes {
        let process = dir.join(pid.to_string());
        fs::create_dir_all(&process).unwrap();
        let stat =
            format!("{pid} ({name}) S 1 {pid} {pid} 0 -1 0 0 0 0 0 5 5 0 0 20 0 2 0 1000 0 0");
        fs::write(process.join("stat"), stat).unwrap();
        let status = format!("Uid:\t{uid}\t{uid}\t{uid}\t{uid}\nVmRSS:\t 64 kB\n");
        fs::write(process.join("status"), status).unwrap();
    }
    dir
}

fn names(source: &ProcFsProcesses) -> Vec<String> {
    let snapshot = source.snapshot().unwrap();
    snapshot.processes.into_iter().map(|p| p.name).collect()
}

#[test]
fn every_process_is_listed_by_default() {
    let root = fake_proc(&[(1, "init", 0), (20, "mine", 1000), (30, "theirs", 1001)]);
    let source = ProcFsProcesses::at(&root, "/nonexistent");
    assert_eq!(names(&source), ["init", "mine", "theirs"]);
}

#[test]
fn only_the_processes_of_one_user_can_be_asked_for() {
    let root = fake_proc(&[(1, "init", 0), (20, "mine", 1000), (30, "theirs", 1001)]);
    let source = ProcFsProcesses::at(&root, "/nonexistent").owned_by(1000);
    assert_eq!(names(&source), ["mine"]);
}

#[test]
fn a_user_with_no_processes_lists_none() {
    let root = fake_proc(&[(1, "init", 0)]);
    let source = ProcFsProcesses::at(&root, "/nonexistent").owned_by(4242);
    assert!(names(&source).is_empty());
}

#[test]
fn the_io_of_a_process_is_read_when_the_file_can_be_and_missing_when_not() {
    let root = fake_proc(&[(20, "mine", 1000), (30, "theirs", 1001)]);
    fs::write(
        root.join("20").join("io"),
        "rchar: 9\nread_bytes: 4096\nwrite_bytes: 512\n",
    )
    .unwrap();
    let snapshot = ProcFsProcesses::at(&root, "/nonexistent")
        .snapshot()
        .unwrap();

    let io = |pid| snapshot.processes.iter().find(|p| p.pid == pid).unwrap().io;

    assert_eq!(
        io(20),
        Some(crate::host::process::IoCounters {
            read_bytes: 4096,
            write_bytes: 512
        })
    );
    assert_eq!(io(30), None, "no readable file, as for another user");
}

#[test]
fn the_current_user_sees_this_process_and_only_their_own() {
    let source = ProcFsProcesses::for_current_user();
    let snapshot = source.snapshot().unwrap();
    assert!(
        snapshot
            .processes
            .iter()
            .any(|p| p.pid == std::process::id())
    );
    let own = fs::read_to_string("/proc/self/status").unwrap();
    let own_uid = parse::uid(&own).unwrap();
    for process in &snapshot.processes {
        let status = fs::read_to_string(format!("/proc/{}/status", process.pid));
        if let Ok(status) = status {
            assert_eq!(parse::uid(&status), Some(own_uid), "{}", process.name);
        }
    }
}

#[test]
fn a_command_line_of_megabytes_is_kept_cut() {
    let root = fake_proc(&[(20, "long", 1000)]);
    fs::write(root.join("20").join("cmdline"), "a".repeat(8 * 1024 * 1024)).unwrap();
    let snapshot = ProcFsProcesses::at(&root, "/nonexistent")
        .snapshot()
        .unwrap();
    assert_eq!(snapshot.processes[0].command.len(), 4096);
}

#[test]
fn a_cgroup_file_of_megabytes_is_read_up_to_the_bound() {
    let root = fake_proc(&[(20, "deep", 1000)]);
    let long = format!("0::/{}\n", "s".repeat(8 * 1024 * 1024));
    fs::write(root.join("20").join("cgroup"), long).unwrap();
    let snapshot = ProcFsProcesses::at(&root, "/nonexistent")
        .snapshot()
        .unwrap();
    assert_eq!(snapshot.processes[0].cgroup.len(), 4096 - "0::".len());
}

#[test]
fn no_more_processes_than_the_bound_are_listed() {
    let root = sysdeck_testutil::TempDir::new("core-proc-many");
    for pid in 1..=(MOST_PROCESSES as u32 + 5) {
        fs::create_dir(root.path().join(pid.to_string())).unwrap();
    }
    let source = ProcFsProcesses::at(root.path(), "/nonexistent");
    assert_eq!(source.pids().unwrap().len(), MOST_PROCESSES);
}
