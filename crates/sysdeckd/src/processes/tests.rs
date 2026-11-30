use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use super::*;

/// A fake `/proc` with a machine `stat` and the given processes (pid, name, uid).
fn fake_proc(processes: &[(u32, &str, u32)]) -> (PathBuf, PathBuf) {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "sysdeckd-proc-{}-{}",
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
        fs::write(
            process.join("status"),
            format!("Uid:\t{uid}\t{uid}\t{uid}\t{uid}\nVmRSS:\t 64 kB\n"),
        )
        .unwrap();
        fs::write(process.join("cmdline"), format!("/bin/{name}\0")).unwrap();
        fs::write(process.join("cgroup"), "0::/system.slice/demo.service\n").unwrap();
    }
    let passwd = dir.join("passwd");
    fs::write(
        &passwd,
        "root:x:0:0::/root:/bin/sh\nalice:x:1000:1000::/home/alice:/bin/sh\n",
    )
    .unwrap();
    (dir, passwd)
}

#[tokio::test]
async fn every_process_of_the_machine_is_listed_whoever_owns_it() {
    let (root, passwd) = fake_proc(&[(1, "init", 0), (20, "editor", 1000)]);
    let list = ProcFs::with_source(Handle::current(), ProcFsProcesses::at(&root, &passwd));

    let snapshot = list.snapshot().await.unwrap();

    let users: Vec<(&str, &str)> = snapshot
        .processes
        .iter()
        .map(|p| (p.name.as_str(), p.user.as_str()))
        .collect();
    assert_eq!(users, [("init", "root"), ("editor", "alice")]);
    assert_eq!(snapshot.cores, 1);
    assert!(snapshot.machine_ticks > 0);
}

#[tokio::test]
async fn a_machine_that_cannot_be_read_is_an_error_with_the_reason() {
    let missing = std::env::temp_dir().join("sysdeckd-no-such-proc");
    let list = ProcFs::with_source(
        Handle::current(),
        ProcFsProcesses::at(&missing, "/nonexistent"),
    );

    let error = list.snapshot().await.unwrap_err();

    assert!(
        error.to_string().contains("could not read the processes"),
        "{error}"
    );
    assert!(error.0.contains("sysdeckd-no-such-proc"), "{error}");
}

#[tokio::test]
async fn the_real_proc_lists_at_least_this_process() {
    let list = ProcFs::new(Handle::current());
    let snapshot = list.snapshot().await.unwrap();
    assert!(
        snapshot
            .processes
            .iter()
            .any(|p| p.pid == std::process::id())
    );
}
