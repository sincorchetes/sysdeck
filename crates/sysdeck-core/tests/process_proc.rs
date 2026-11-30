//! Integration test: `ProcFsProcesses` against a directory laid out like `/proc`, and
//! against the real one.

use std::{
    fs,
    path::{Path, PathBuf},
};

use sysdeck_core::host::process::{ProcFsProcesses, ProcessSource};

fn fixture(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("stat"),
        "cpu  4 0 4 40 0\ncpu0 2 0 2 20 0\ncpu1 2 0 2 20 0\n",
    )
    .unwrap();
    fs::write(
        dir.join("passwd"),
        "root:x:0:0::/root:/bin/sh\nann:x:1000:100::/h:/sh\n",
    )
    .unwrap();
    dir
}

fn add_process(dir: &Path, pid: u32, stat: &str, status: &str, cmdline: &str, cgroup: &str) {
    let p = dir.join(pid.to_string());
    fs::create_dir_all(&p).unwrap();
    fs::write(p.join("stat"), stat).unwrap();
    fs::write(p.join("status"), status).unwrap();
    fs::write(p.join("cmdline"), cmdline).unwrap();
    fs::write(p.join("cgroup"), cgroup).unwrap();
}

const STAT: &str = "7 (sshd) S 1 7 7 0 -1 0 0 0 0 0 5 5 0 0 20 0 2 0 123 0 0";

#[test]
fn it_reads_each_process_and_the_machine_ticks() {
    let dir = fixture("process_proc_ok");
    add_process(
        &dir,
        7,
        STAT,
        "Uid:\t1000\t1000\t1000\t1000\nVmRSS:\t100 kB\n",
        "sshd\0-D\0",
        "0::/system.slice/sshd.service\n",
    );
    add_process(
        &dir,
        2,
        "2 (kthreadd) S 0 0 0 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 1 0 0",
        "Uid:\t0\n",
        "",
        "0::/\n",
    );
    fs::create_dir_all(dir.join("self")).unwrap();

    let snapshot = ProcFsProcesses::at(&dir, dir.join("passwd"))
        .snapshot()
        .unwrap();

    assert_eq!((snapshot.machine_ticks, snapshot.cores), (48, 2));
    let pids: Vec<u32> = snapshot.processes.iter().map(|p| p.pid).collect();
    assert_eq!(pids, [2, 7]);
    let sshd = &snapshot.processes[1];
    assert_eq!(sshd.user, "ann");
    assert_eq!(sshd.command, "sshd -D");
    assert_eq!(sshd.unit.as_deref(), Some("sshd.service"));
    assert_eq!(sshd.cgroup, "/system.slice/sshd.service");
    assert_eq!(
        (sshd.cpu_ticks, sshd.resident_bytes, sshd.threads),
        (10, 102_400, 2)
    );
    let kernel = &snapshot.processes[0];
    assert_eq!(
        (
            kernel.command.as_str(),
            kernel.user.as_str(),
            kernel.resident_bytes
        ),
        ("[kthreadd]", "root", 0)
    );
    assert_eq!(kernel.cgroup, "/", "the root cgroup, with no unit");
}

#[test]
fn a_process_that_vanishes_half_read_is_skipped() {
    let dir = fixture("process_proc_vanished");
    fs::create_dir_all(dir.join("9")).unwrap();
    fs::write(dir.join("9").join("stat"), STAT).unwrap();

    let snapshot = ProcFsProcesses::at(&dir, dir.join("passwd"))
        .snapshot()
        .unwrap();
    assert!(snapshot.processes.is_empty());
}

#[test]
fn unknown_users_and_a_missing_passwd_show_the_number() {
    let dir = fixture("process_proc_nouser");
    add_process(&dir, 7, STAT, "Uid:\t4242\n", "x", "");
    let snapshot = ProcFsProcesses::at(&dir, dir.join("nope"))
        .snapshot()
        .unwrap();
    assert_eq!(snapshot.processes[0].user, "4242");
}

#[test]
fn a_missing_proc_is_reported_with_its_path() {
    let err = ProcFsProcesses::at("/does/not/exist", "/nope")
        .snapshot()
        .unwrap_err();
    assert!(err.contains("/does/not/exist"), "{err}");
}

#[test]
fn the_real_proc_lists_this_very_process() {
    let snapshot = ProcFsProcesses::new().snapshot().unwrap();
    let me = snapshot
        .processes
        .iter()
        .find(|p| p.pid == std::process::id());
    assert!(me.is_some_and(|p| p.resident_bytes > 0 && !p.command.is_empty()));
    assert!(snapshot.cores > 0 && snapshot.machine_ticks > 0);
}
