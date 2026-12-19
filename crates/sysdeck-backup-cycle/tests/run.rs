#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{self, Write};

use common::*;
use sysdeck_backup_cycle::{Trial, run_cycle, status, succeeded, summary, sweep};
use sysdeck_backup_lvm::{FileJournal, RunLock};
use sysdeck_backup_snap::*;
use sysdeck_backup_wire::CycleRequest;

fn request() -> CycleRequest {
    CycleRequest {
        vg: name("vg0"),
        lv: name("data"),
    }
}

fn run(world: &World, id: u64) -> (Option<Report>, String) {
    let mut out = Vec::new();
    let report = run_cycle(
        &world.paths,
        &request(),
        RunId::new(id),
        NOW,
        &mut out,
        &mut Trial,
    );
    (report, String::from_utf8(out).unwrap())
}

#[test]
fn a_run_begins_says_so_ends_and_leaves_nothing() {
    let world = World::new("vg0/data\n");
    let (report, said) = run(&world, 0xab);
    assert_eq!(said, "OK run=00000000000000ab\nEND state=done copied=0\n");
    assert!(succeeded(&report));
    assert_eq!(world.leftovers(), (vec![], vec![]));
    assert_eq!(
        world.state_files(),
        Vec::<String>::new(),
        "no lock and no journal remain"
    );
}

#[test]
fn a_volume_that_is_not_on_the_list_is_refused_before_anything_is_asked_of_anyone() {
    let world = World::new("vg0/home\n");
    let (report, said) = run(&world, 0xab);
    assert_eq!(
        (said.as_str(), succeeded(&report)),
        ("ERR refused\n", false)
    );
    assert_eq!(world.calls(), 0, "no class was called");
    assert_eq!(
        world.state_files(),
        Vec::<String>::new(),
        "not even a lock was made"
    );
}

#[test]
fn a_list_that_cannot_be_read_is_a_failure_and_not_a_permission() {
    let world = World::new("vg0/data\n");
    std::fs::write(&world.paths.volumes, "vg0/data\nvg0/data\n").unwrap();
    assert_eq!(run(&world, 1).1, "ERR failed\n");
    std::fs::remove_file(&world.paths.volumes).unwrap();
    assert_eq!(run(&world, 1).1, "ERR failed\n");
}

#[test]
fn a_volume_that_does_not_exist_is_refused_and_its_lock_is_given_back() {
    let world = World::new("vg0/data\nvg0/ghost\n");
    let ghost = CycleRequest {
        vg: name("vg0"),
        lv: name("ghost"),
    };
    let mut out = Vec::new();
    let report = run_cycle(
        &world.paths,
        &ghost,
        RunId::new(2),
        NOW,
        &mut out,
        &mut Trial,
    );
    assert_eq!(
        (String::from_utf8(out).unwrap().as_str(), report.is_none()),
        ("ERR refused\n", true)
    );
    assert_eq!(world.state_files(), Vec::<String>::new());
}

#[test]
fn a_run_id_that_is_taken_is_busy_and_the_lock_of_the_other_is_not_touched() {
    let world = World::new("vg0/data\n");
    let held = RunLock::take(&world.paths.state_dir, RunId::new(0xab)).unwrap();
    assert_eq!(run(&world, 0xab).1, "ERR busy\n");
    assert_eq!(
        world.state_files(),
        ["00000000000000ab.lock"],
        "the holder still holds it"
    );
    drop(held);
}

#[test]
fn classes_that_cannot_be_reached_are_a_failure_and_the_lock_is_given_back() {
    let world = World::silent("vg0/data\n");
    assert_eq!(run(&world, 3).1, "ERR failed\n");
    assert_eq!(world.state_files(), Vec::<String>::new());
}

#[test]
fn a_run_that_fails_says_how_it_ended_and_what_it_could_not_remove_stays_for_the_sweep() {
    let world = World::new("vg0/data\n");
    world
        .fake
        .lock()
        .unwrap()
        .fail(Step::Mount, RunnerError::Failed);
    let (report, said) = run(&world, 0xab);
    assert_eq!(
        said,
        "OK run=00000000000000ab\nEND state=aborted copied=0\n"
    );
    assert_eq!(report.unwrap().end, State::Aborted);
    assert_eq!(world.leftovers(), (vec![], vec![]));
    world.fake.lock().unwrap().heal(Step::Mount);
    world
        .fake
        .lock()
        .unwrap()
        .fail(Step::Remove, RunnerError::Busy);
    let (report, said) = run(&world, 0xcd);
    assert_eq!(said, "OK run=00000000000000cd\nEND state=dirty copied=0\n");
    assert_eq!(report.unwrap().end, State::Dirty);
    assert_eq!(world.leftovers().0.len(), 1, "the snapshot is still there");
    assert_eq!(
        world.state_files(),
        ["00000000000000cd.state"],
        "named in the journal, no lock held"
    );
    world.fake.lock().unwrap().heal(Step::Remove);
    let swept = sweep(&world.paths).unwrap();
    assert_eq!(
        summary(&swept),
        "removed=1 unmounted=0 kept=0 failed=0 lookalikes=0 journals=1"
    );
    assert_eq!(world.leftovers(), (vec![], vec![]));
    assert_eq!(world.state_files(), Vec::<String>::new());
}

#[test]
fn the_other_end_going_away_does_not_stop_a_run() {
    struct Gone;
    impl Write for Gone {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }
    let world = World::new("vg0/data\n");
    let report = run_cycle(
        &world.paths,
        &request(),
        RunId::new(9),
        NOW,
        Gone,
        &mut Trial,
    );
    assert!(succeeded(&report));
    assert_eq!(world.leftovers(), (vec![], vec![]));
}

#[test]
fn what_a_run_that_was_killed_left_is_swept_and_a_sweep_that_cannot_list_touches_nothing() {
    let world = World::new("vg0/data\n");
    let mount = world.mount_of(0xab);
    world.fake.lock().unwrap().seed(SNAP, true, Some(&mount));
    let owned = Owned {
        vg: name("vg0"),
        snapshot: SnapshotName::parse(SNAP).unwrap(),
        mount: Some(mount),
    };
    FileJournal::new(&world.paths.state_dir, &world.paths.mount_root)
        .record(RunId::new(0xab), &owned)
        .unwrap();
    let swept = sweep(&world.paths).unwrap();
    assert_eq!(
        summary(&swept),
        "removed=1 unmounted=1 kept=0 failed=0 lookalikes=0 journals=1"
    );
    assert_eq!(world.leftovers(), (vec![], vec![]));
    let silent = World::silent("vg0/data\n");
    assert_eq!(
        sweep(&silent.paths),
        Err(SweepError::Inventory(RunnerError::Failed))
    );
}

#[test]
fn the_status_says_which_runs_are_going_and_which_left_something() {
    let world = World::new("vg0/data\n");
    let journal = |run: u64| {
        let owned = Owned {
            vg: name("vg0"),
            snapshot: SnapshotName::new(NOW, RunId::new(run)).unwrap(),
            mount: None,
        };
        FileJournal::new(&world.paths.state_dir, &world.paths.mount_root)
            .record(RunId::new(run), &owned)
            .unwrap();
    };
    assert!(status(&world.paths).is_empty());
    journal(1);
    journal(2);
    let held = RunLock::take(&world.paths.state_dir, RunId::new(2)).unwrap();
    let mut lines = status(&world.paths);
    lines.sort();
    assert_eq!(
        lines,
        ["run 0000000000000001 left", "run 0000000000000002 alive"]
    );
    drop(held);
}

#[test]
fn a_trial_copies_nothing_and_asks_once_whether_to_go_on() {
    use sysdeck_backup_snap::{Capture, Copied, CopyFailure};
    let mut asked = 0;
    assert_eq!(
        Trial.copy(std::path::Path::new("/x"), &mut || {
            asked += 1;
            true
        }),
        Ok(Copied::Nothing)
    );
    assert_eq!(asked, 1);
    assert_eq!(
        Trial.copy(std::path::Path::new("/x"), &mut || false),
        Err(CopyFailure::Stopped)
    );
}
