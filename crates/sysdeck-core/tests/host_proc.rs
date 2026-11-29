//! Integration test: `ProcHost` against a directory laid out like `/proc`, and
//! against the real one.

use std::{fs, path::PathBuf};

use sysdeck_core::host::{HostSource, ProcHost};

fn fixture(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (file, text) in files {
        fs::write(dir.join(file), text).unwrap();
    }
    dir
}

const FILES: [(&str, &str); 4] = [
    ("stat", "cpu  3 0 1 8 1\ncpu0 3 0 1 8 1\n"),
    (
        "meminfo",
        "MemTotal: 100 kB\nMemAvailable: 40 kB\nSwapTotal: 10 kB\nSwapFree: 10 kB\n",
    ),
    ("loadavg", "1.50 1.00 0.50 1/100 42\n"),
    ("uptime", "90.5 10.0\n"),
];

#[test]
fn it_reads_every_file_into_one_snapshot() {
    let dir = fixture("host_proc_ok", &FILES);
    let snapshot = ProcHost::at(dir).snapshot().unwrap();
    assert_eq!(snapshot.cores.len(), 1);
    assert_eq!(snapshot.cores[0].total, 13);
    assert_eq!(snapshot.memory.used(), 60 * 1024);
    assert_eq!(snapshot.load.one, 1.5);
    assert_eq!(snapshot.uptime.as_secs(), 90);
}

#[test]
fn a_missing_file_is_reported_with_its_path() {
    let dir = fixture("host_proc_missing", &FILES[..3]);
    let err = ProcHost::at(dir).snapshot().unwrap_err();
    assert!(err.contains("uptime"), "{err}");
}

#[test]
fn a_malformed_file_is_reported() {
    let mut files = FILES;
    files[2] = ("loadavg", "nonsense\n");
    let dir = fixture("host_proc_bad", &files);
    assert!(ProcHost::at(dir).snapshot().is_err());
}

#[test]
fn the_real_proc_reads_on_this_machine() {
    let snapshot = ProcHost::new().snapshot().unwrap();
    assert!(!snapshot.cores.is_empty());
    assert!(snapshot.memory.total > 0);
    assert!(snapshot.uptime.as_secs() > 0);
}
