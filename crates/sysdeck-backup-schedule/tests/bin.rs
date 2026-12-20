//! The program as the timer starts it, against sockets that are served by threads of the test.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;

use sysdeck_backup_snap::{CopyFailure, LvmName, Receipt};
use sysdeck_backup_state::{Outcome, VolumeState, read, record};
use sysdeck_backup_wire::{CaptureRequest, Copier, Reach, read_line, serve_capture};
use sysdeck_testutil::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-schedule");

struct Answering(Reach);

impl Copier for Answering {
    fn copy(&mut self, _: &CaptureRequest) -> Result<Receipt, CopyFailure> {
        Err(CopyFailure::Failed)
    }
    fn probe(&mut self) -> Result<Reach, CopyFailure> {
        Ok(self.0)
    }
}

struct World {
    dir: TempDir,
    asked: Arc<Mutex<Vec<String>>>,
}

impl World {
    fn new() -> Self {
        let dir = TempDir::new("schedule-bin");
        std::fs::write(dir.path().join("volumes"), "vg0/a /a\nvg0/b /b\n").unwrap();
        std::fs::create_dir(dir.path().join("history")).unwrap();
        Self {
            dir,
            asked: Arc::default(),
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// The class that copies answers the probe with `reach`, as many times as it is asked.
    fn disk(&self, reach: Reach) {
        let listener = UnixListener::bind(self.at("capture.sock")).unwrap();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = serve_capture(&stream, &mut Answering(reach), || {});
            }
        });
    }

    /// The driver of the runs says `said` to each request and closes, and notes what was asked.
    fn driver(&self, said: &'static str) {
        let listener = UnixListener::bind(self.at("cycle.sock")).unwrap();
        let asked = Arc::clone(&self.asked);
        thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let line = read_line(&stream).unwrap();
                asked.lock().unwrap().push(line);
                let _ = stream.write_all(said.as_bytes());
            }
        });
    }

    fn run(&self) -> (Option<i32>, String) {
        let out = Command::new(BIN)
            .args(["--volumes".into(), self.at("volumes")])
            .args(["--history".into(), self.at("history")])
            .args(["--profile".into(), self.at("profile")])
            .args(["--capture".into(), self.at("capture.sock")])
            .args(["--cycle".into(), self.at("cycle.sock")])
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stderr).unwrap())
    }

    fn state(&self, lv: &str) -> Option<VolumeState> {
        let name = |t: &str| LvmName::new(t).unwrap();
        read(&self.at("history"), &name("vg0"), &name(lv)).unwrap()
    }

    fn last(&self, lv: &str) -> Option<Outcome> {
        self.state(lv).and_then(|s| s.last).map(|(_, o)| o)
    }
}

const WELL: &str = "OK run=00000000000000ab\nEND state=done copied=1 snapshot=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n";

#[test]
fn a_destination_that_is_there_and_runs_that_end_well_make_a_clean_pass() {
    let world = World::new();
    world.disk(Reach::Reachable);
    world.driver(WELL);
    let (status, said) = world.run();
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("2 done"), "{said}");
    assert_eq!(
        *world.asked.lock().unwrap(),
        ["cycle vg=vg0 lv=a", "cycle vg=vg0 lv=b"]
    );
}

#[test]
fn a_disk_that_is_away_ends_well_and_leaves_its_mark() {
    let world = World::new();
    world.disk(Reach::Offline);
    let (status, said) = world.run();
    assert_eq!(status, Some(0), "{said}");
    assert_eq!(world.last("a"), Some(Outcome::Offline));
    assert!(said.contains("2 offline"), "{said}");
}

#[test]
fn another_repository_in_its_place_ends_the_program_with_one() {
    let world = World::new();
    world.disk(Reach::Wrong);
    let (status, said) = world.run();
    assert_eq!(
        (status, world.last("b")),
        (Some(1), Some(Outcome::Failed)),
        "{said}"
    );
}

#[test]
fn nobody_at_the_sockets_is_a_failure_that_is_noted() {
    let world = World::new();
    let (status, said) = world.run();
    assert_eq!(
        (status, world.last("a")),
        (Some(1), Some(Outcome::Failed)),
        "{said}"
    );
    let other = World::new();
    other.disk(Reach::Reachable);
    let (status, said) = other.run();
    assert_eq!(
        (status, other.last("a")),
        (Some(1), Some(Outcome::Failed)),
        "no driver: {said}"
    );
}

#[test]
fn a_run_that_is_refused_is_a_failure_one_that_is_busy_is_not_and_one_cut_short_is_lost() {
    for (said, status, last) in [
        ("ERR busy\n", 0, Outcome::Busy),
        ("ERR refused\n", 1, Outcome::Failed),
        ("ERR failed\n", 1, Outcome::Failed),
        ("OK run=00000000000000ab\n", 1, Outcome::Failed),
        ("nonsense\n", 1, Outcome::Failed),
    ] {
        let world = World::new();
        world.disk(Reach::Reachable);
        world.driver(said);
        let (code, err) = world.run();
        assert_eq!(
            (code, world.last("a")),
            (Some(status), Some(last)),
            "{said:?}: {err}"
        );
    }
}

#[test]
fn a_run_that_ended_badly_has_written_its_own_record_and_the_program_adds_none() {
    let world = World::new();
    world.disk(Reach::Reachable);
    world.driver("OK run=00000000000000ab\nEND state=aborted copied=0\n");
    let (status, said) = world.run();
    assert_eq!((status, world.state("a")), (Some(1), None), "{said}");
}

#[test]
fn what_is_not_due_needs_no_socket_at_all() {
    let world = World::new();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for lv in ["a", "b"] {
        let name = |t: &str| LvmName::new(t).unwrap();
        record(
            &world.at("history"),
            &name("vg0"),
            &name(lv),
            now,
            Outcome::Done,
        )
        .unwrap();
    }
    let (status, said) = world.run();
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("2 not due"), "{said}");
}

#[test]
fn a_profile_or_a_list_that_cannot_be_used_schedules_nothing_and_says_so() {
    let world = World::new();
    std::fs::write(world.at("profile"), "interval_hours=0\n").unwrap();
    world.disk(Reach::Reachable);
    world.driver(WELL);
    let (status, said) = world.run();
    assert_eq!(status, Some(2), "{said}");
    assert!(world.asked.lock().unwrap().is_empty());
    std::fs::remove_file(world.at("profile")).unwrap();
    std::fs::write(world.at("volumes"), "not a volume\n").unwrap();
    assert_eq!(world.run().0, Some(2));
    let out = Command::new(BIN).arg("--nothing").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(BIN).arg("--volumes").output().unwrap();
    assert_eq!(out.status.code(), Some(2), "an option needs its value");
}

#[test]
fn a_profile_with_a_week_holds_back_what_the_default_would_run() {
    let world = World::new();
    std::fs::write(world.at("profile"), "interval_hours=168\n").unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for lv in ["a", "b"] {
        let name = |t: &str| LvmName::new(t).unwrap();
        record(
            &world.at("history"),
            &name("vg0"),
            &name(lv),
            now - 3 * 24 * 3600,
            Outcome::Done,
        )
        .unwrap();
    }
    let (status, said) = world.run();
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("2 not due"), "{said}");
}
