use sysdeck_testutil::TempDir;

use super::*;

/// A fake `/proc` with a machine `stat` and the given processes (pid, name, uid). It is a
/// folder of the test, taken away when the test ends: some of these hold files of megabytes.
fn fake_proc(processes: &[(u32, &str, u32)]) -> TempDir {
    let root = TempDir::new("core-proc");
    let dir = root.path();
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
    root
}

fn names(source: &ProcFsProcesses) -> Vec<String> {
    let snapshot = source.snapshot().unwrap();
    snapshot.processes.into_iter().map(|p| p.name).collect()
}

#[test]
fn every_process_is_listed_by_default() {
    let root = fake_proc(&[(1, "init", 0), (20, "mine", 1000), (30, "theirs", 1001)]);
    let source = ProcFsProcesses::at(root.path(), "/nonexistent");
    assert_eq!(names(&source), ["init", "mine", "theirs"]);
}

#[test]
fn only_the_processes_of_one_user_can_be_asked_for() {
    let root = fake_proc(&[(1, "init", 0), (20, "mine", 1000), (30, "theirs", 1001)]);
    let source = ProcFsProcesses::at(root.path(), "/nonexistent").owned_by(1000);
    assert_eq!(names(&source), ["mine"]);
}

#[test]
fn a_user_with_no_processes_lists_none() {
    let root = fake_proc(&[(1, "init", 0)]);
    let source = ProcFsProcesses::at(root.path(), "/nonexistent").owned_by(4242);
    assert!(names(&source).is_empty());
}

#[test]
fn the_io_of_a_process_is_read_when_the_file_can_be_and_missing_when_not() {
    let root = fake_proc(&[(20, "mine", 1000), (30, "theirs", 1001)]);
    fs::write(
        root.path().join("20").join("io"),
        "rchar: 9\nread_bytes: 4096\nwrite_bytes: 512\n",
    )
    .unwrap();
    let snapshot = ProcFsProcesses::at(root.path(), "/nonexistent")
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
    fs::write(
        root.path().join("20").join("cmdline"),
        "a".repeat(8 * 1024 * 1024),
    )
    .unwrap();
    let snapshot = ProcFsProcesses::at(root.path(), "/nonexistent")
        .snapshot()
        .unwrap();
    assert_eq!(snapshot.processes[0].command.len(), MOST_TEXT as usize);
}

#[test]
fn a_cgroup_file_of_megabytes_is_read_up_to_the_bound() {
    let root = fake_proc(&[(20, "deep", 1000)]);
    let long = format!("0::/{}\n", "s".repeat(8 * 1024 * 1024));
    fs::write(root.path().join("20").join("cgroup"), long).unwrap();
    let snapshot = ProcFsProcesses::at(root.path(), "/nonexistent")
        .snapshot()
        .unwrap();
    assert_eq!(
        snapshot.processes[0].cgroup.len(),
        MOST_TEXT as usize - "0::".len()
    );
}

#[test]
fn no_more_processes_than_the_bound_are_listed() {
    let root = TempDir::new("core-proc-many");
    for pid in 1..=(MOST_PROCESSES as u32 + 5) {
        fs::create_dir(root.path().join(pid.to_string())).unwrap();
    }
    let source = ProcFsProcesses::at(root.path(), "/nonexistent");
    assert_eq!(source.pids().unwrap().len(), MOST_PROCESSES);
}

fn write(root: &TempDir, pid: u32, file: &str, text: &str) {
    fs::write(root.path().join(pid.to_string()).join(file), text).unwrap();
}

fn process(snapshot: &ProcessSnapshot, pid: u32) -> &RawProcess {
    snapshot.processes.iter().find(|p| p.pid == pid).unwrap()
}

#[test]
fn past_the_room_of_one_list_a_process_is_listed_by_its_name_alone() {
    let root = fake_proc(&[
        (20, "first", 1000),
        (30, "second", 1000),
        (40, "third", 1000),
    ]);
    for pid in [20, 30, 40] {
        write(&root, pid, "cmdline", "/usr/bin/program\0--option\0");
        write(&root, pid, "cgroup", "0::/user.slice/app-x.service\n");
    }
    let mut source = ProcFsProcesses::at(root.path(), "/nonexistent");
    let one = source.snapshot().unwrap();
    let each = {
        let p = process(&one, 20);
        p.command.len() + p.cgroup.len() + p.unit.as_ref().map_or(0, String::len)
    };
    // Room for two, and one byte short of the third.
    source.most_text = 3 * each - 1;
    let snapshot = source.snapshot().unwrap();
    assert_eq!(process(&snapshot, 30).command, "/usr/bin/program --option");
    let last = process(&snapshot, 40);
    assert_eq!(
        (last.command.as_str(), last.cgroup.as_str(), &last.unit),
        ("third", "", &None)
    );
    // Exactly the room of three, and all of them are whole.
    source.most_text = 3 * each;
    let snapshot = source.snapshot().unwrap();
    assert_eq!(process(&snapshot, 40).command, "/usr/bin/program --option");
    assert_eq!(
        snapshot.processes.iter().map(|p| p.pid).collect::<Vec<_>>(),
        [20, 30, 40]
    );
}

#[test]
fn the_user_and_the_cgroup_are_read_again_and_an_exec_gives_its_new_command() {
    let root = fake_proc(&[(20, "shell", 1000)]);
    write(&root, 20, "cmdline", "sh\0");
    write(&root, 20, "cgroup", "0::/user.slice/one.service\n");
    let users = root.path().join("passwd");
    fs::write(
        &users,
        "ana:x:1000:1000::/:/bin/sh\nroot:x:0:0::/:/bin/sh\n",
    )
    .unwrap();
    let source = ProcFsProcesses::at(root.path(), &users);
    let before = source.snapshot().unwrap();
    assert_eq!(process(&before, 20).user, "ana");
    // The same process: a setuid, a move to another cgroup and a new command line, with no exec.
    write(&root, 20, "status", "Uid:\t0\t0\t0\t0\nVmRSS:\t 64 kB\n");
    write(&root, 20, "cgroup", "0::/system.slice/two.service\n");
    write(&root, 20, "cmdline", "changed\0");
    let after = source.snapshot().unwrap();
    let now = process(&after, 20);
    assert_eq!(now.user, "root");
    assert_eq!(now.unit.as_deref(), Some("two.service"));
    assert_eq!(
        now.command, "sh",
        "a program that runs on keeps its command line"
    );
    // An exec: the name changes with the program.
    let stat = "20 (python) S 1 20 20 0 -1 0 0 0 0 0 5 5 0 0 20 0 2 0 1000 0 0";
    write(&root, 20, "stat", stat);
    let exec = source.snapshot().unwrap();
    assert_eq!(process(&exec, 20).command, "changed");
    assert_eq!(
        source.commands.lock().unwrap().len(),
        1,
        "the old program is forgotten"
    );
}
