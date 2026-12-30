//! Two writers of the records of one folder take turns (finding A-29 of the audit of
//! 2026-12-29): the driver of the runs and the calendar both read a record, change it and write
//! it, and two runs of one source may end at once.

use std::{fs::File, sync::mpsc, thread, time::Duration};

use sysdeck_backup_snap::Source;
use sysdeck_backup_state::{Outcome, read_of, record_of};
use sysdeck_testutil::TempDir;

fn source() -> Source {
    Source::parse("vg0/data").unwrap()
}

#[test]
fn a_writer_waits_while_another_holds_the_folder() {
    let dir = TempDir::new("state-turns");
    let held = File::open(dir.path()).unwrap();
    rustix::fs::flock(&held, rustix::fs::FlockOperation::LockExclusive).unwrap();
    let (done, finished) = mpsc::channel();
    let path = dir.path().to_owned();
    let writer = thread::spawn(move || {
        let after = record_of(&path, &source(), 100, Outcome::Done);
        done.send(()).unwrap();
        after
    });
    assert!(
        finished.recv_timeout(Duration::from_millis(300)).is_err(),
        "it wrote while the folder was held"
    );
    assert_eq!(read_of(dir.path(), &source()).unwrap(), None);
    drop(held);
    writer.join().unwrap().unwrap();
    assert_eq!(
        read_of(dir.path(), &source()).unwrap().unwrap().ok,
        Some(100)
    );
}

#[test]
fn two_runs_that_end_at_once_both_count() {
    for round in 0..50_u64 {
        let dir = TempDir::new("state-turns");
        let (one, two) = (dir.path().to_owned(), dir.path().to_owned());
        let done = thread::spawn(move || record_of(&one, &source(), 100 + round, Outcome::Done));
        let failed =
            thread::spawn(move || record_of(&two, &source(), 200 + round, Outcome::Failed));
        done.join().unwrap().unwrap();
        failed.join().unwrap().unwrap();
        let state = read_of(dir.path(), &source()).unwrap().unwrap();
        assert_eq!(
            (state.ok, state.failed),
            (Some(100 + round), Some(200 + round)),
            "round {round}"
        );
    }
}
