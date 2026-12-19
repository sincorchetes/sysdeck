#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use common::*;
use sysdeck_backup_snap::*;
use sysdeck_backup_wire::{Class, SocketRunner, UnixConnect, serve};
use sysdeck_testutil::TempDir;

const WAIT: Duration = Duration::from_secs(10);
const MOUNTS: &str = "/run/sysdeck-backup-mnt";

fn config() -> Config {
    Config {
        run_dir: PathBuf::from(MOUNTS),
        limits: Limits::default(),
    }
}

fn request() -> sysdeck_backup_snap::Request {
    sysdeck_backup_snap::Request {
        pin: pin(),
        run: RunId::new(0xab),
        now: 1_800_000_000,
    }
}

#[test]
fn a_whole_run_goes_through_the_sockets_and_ends_as_if_it_did_not() {
    for layer in [Layer::Classic, Layer::Thin] {
        let pairs = Pairs::new(layer);
        let shared = Arc::clone(&pairs.runner);
        let mut runner = SocketRunner::new(pairs, WAIT);
        let (mut journal, mut capture, config) =
            (MemoryJournal::default(), FakeCapture::new(3), config());
        let report = Cycle {
            config: &config,
            runner: &mut runner,
            journal: &mut journal,
            capture: &mut capture,
        }
        .run(&request());
        assert_eq!(report.end, State::Done, "{layer:?} {report:?}");
        assert_eq!(report.cause, None);
        let spy = shared.lock().unwrap();
        assert!(spy.inner.snapshots().is_empty() && spy.inner.mounts().is_empty());
        assert_eq!(
            spy.mounted_with,
            [mount_options(FsKind::Xfs)],
            "the options are the class's own"
        );
        assert_eq!(
            capture.seen,
            Some(PathBuf::from(format!("{MOUNTS}/00000000000000ab")))
        );
    }
}

#[test]
fn each_call_goes_to_the_class_of_its_job() {
    let pairs = Pairs::new(Layer::Classic);
    let opened = Arc::clone(&pairs.opened);
    let mut runner = SocketRunner::new(pairs, WAIT);
    let (mut journal, mut capture, config) =
        (MemoryJournal::default(), FakeCapture::new(0), config());
    Cycle {
        config: &config,
        runner: &mut runner,
        journal: &mut journal,
        capture: &mut capture,
    }
    .run(&request());
    let calls = opened.lock().unwrap().clone();
    assert_eq!(
        calls.iter().filter(|c| **c == Class::Mount).count(),
        2,
        "mount and unmount: {calls:?}"
    );
    assert!(
        calls.iter().filter(|c| **c == Class::Snapshot).count() >= 6,
        "{calls:?}"
    );
}

#[test]
fn the_sweep_removes_what_a_killed_run_left_through_the_sockets() {
    let pairs = Pairs::new(Layer::Classic);
    let shared = Arc::clone(&pairs.runner);
    let mount = PathBuf::from(format!("{MOUNTS}/00000000000000ab"));
    {
        let mut spy = shared.lock().unwrap();
        spy.inner.seed(SNAP, true, Some(&mount));
        spy.inner.seed("data-snap", false, None);
    }
    let mut runner = SocketRunner::new(pairs, WAIT);
    let (mut journal, mut live, config) = (MemoryJournal::default(), FakeLive::default(), config());
    let report = Sweeper {
        config: &config,
        runner: &mut runner,
        journal: &mut journal,
        live: &mut live,
    }
    .sweep()
    .unwrap();
    assert_eq!(report.removed.len(), 1);
    assert_eq!(report.unmounted, [mount]);
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(
        shared.lock().unwrap().inner.snapshots(),
        ["data-snap"],
        "what is not ours stays"
    );
}

#[test]
fn every_failure_of_a_step_comes_back_with_its_kind() {
    let kinds = [
        RunnerError::Failed,
        RunnerError::Gone,
        RunnerError::Busy,
        RunnerError::TimedOut,
    ];
    for why in kinds {
        let pairs = Pairs::new(Layer::Classic);
        let shared = Arc::clone(&pairs.runner);
        let mut runner = SocketRunner::new(pairs, WAIT);
        let at = PathBuf::from(format!("{MOUNTS}/x"));
        for step in [
            Step::Inspect,
            Step::Create,
            Step::Activate,
            Step::Mount,
            Step::Usage,
            Step::Unmount,
            Step::Remove,
            Step::List,
            Step::Find,
        ] {
            shared.lock().unwrap().inner.fail(step, why);
        }
        assert_eq!(runner.inspect(&pin()), Err(why));
        assert_eq!(runner.create(&plan(Some(1))), Err(why));
        assert_eq!(runner.activate(&snap_ref()), Err(why));
        assert_eq!(
            runner.mount(&snap_ref(), &at, mount_options(FsKind::Xfs)),
            Err(why)
        );
        assert_eq!(runner.usage(&snap_ref()), Err(why));
        assert_eq!(runner.unmount(&at), Err(why));
        assert_eq!(runner.remove(&snap_ref()), Err(why));
        assert_eq!(runner.list(), Err(why));
        assert_eq!(runner.find(&name("vg0"), &name("data")), Err(why));
    }
}

#[test]
fn a_usage_a_listing_and_a_pool_cross_with_their_numbers() {
    let pairs = Pairs::new(Layer::Thin);
    let shared = Arc::clone(&pairs.runner);
    let mut runner = SocketRunner::new(pairs, WAIT);
    let found = runner.inspect(&pin()).unwrap();
    assert_eq!(
        found.pool,
        Some(PoolUse {
            data: Tenths::percent(10),
            meta: Tenths::percent(5)
        })
    );
    assert_eq!(
        (found.layer, found.bytes, found.vg_free),
        (Layer::Thin, 40 << 30, 100 << 30)
    );
    let made = runner.create(&plan(None)).unwrap();
    assert_eq!(made.name.as_str(), SNAP);
    let dropped = Usage::Classic {
        used: Tenths::new(1000).unwrap(),
        invalid: true,
    };
    let thin = Usage::Thin(PoolUse {
        data: Tenths::new(921).unwrap(),
        meta: Tenths::new(7).unwrap(),
    });
    shared.lock().unwrap().inner.usage = [dropped, thin].into();
    assert_eq!(runner.usage(&made).unwrap(), dropped);
    assert_eq!(runner.usage(&made).unwrap(), thin);
    let odd = PathBuf::from("/mnt/a disk");
    shared
        .lock()
        .unwrap()
        .inner
        .seed("other", false, Some(&odd));
    let seen = runner.list().unwrap();
    let other = seen.iter().find(|s| s.lv.as_str() == "other").unwrap();
    assert_eq!(
        other.mounted_at,
        Some(PathBuf::from("/?")),
        "a path that is not plain is marked"
    );
    assert!(!other.tagged);
    let tagged = seen.iter().find(|s| s.lv.as_str() == SNAP).unwrap();
    assert!(tagged.tagged && tagged.mounted_at.is_none());
}

#[test]
fn the_real_sockets_of_two_classes_work_and_a_missing_one_is_a_failure() {
    let dir = TempDir::new("wire");
    let (snapshot, mount) = (
        dir.path().join("snapshot.sock"),
        dir.path().join("mount.sock"),
    );
    let runner = Arc::new(Mutex::new(Spy::new(Layer::Classic)));
    for (path, class) in [(&snapshot, Class::Snapshot), (&mount, Class::Mount)] {
        let listener = UnixListener::bind(path).unwrap();
        let runner = Arc::clone(&runner);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut spy = runner.lock().unwrap();
                let _ = serve(class, &stream, &stream, &mut *spy);
            }
        });
    }
    let mut client = SocketRunner::new(UnixConnect::new(&snapshot, &mount), WAIT);
    assert_eq!(client.inspect(&pin()).unwrap().at, pin());
    let at = PathBuf::from(format!("{MOUNTS}/00000000000000ab"));
    let made = client.create(&plan(Some(1))).unwrap();
    client
        .mount(&made, &at, mount_options(FsKind::Xfs))
        .unwrap();
    client.unmount(&at).unwrap();
    client.remove(&made).unwrap();
    let mut gone = SocketRunner::new(
        UnixConnect::new(dir.path().join("none"), dir.path().join("none")),
        WAIT,
    );
    assert_eq!(gone.inspect(&pin()), Err(RunnerError::Failed));
}

#[test]
fn a_class_that_gets_the_other_classes_socket_refuses() {
    let dir = TempDir::new("wire");
    let both = dir.path().join("only.sock");
    let listener = UnixListener::bind(&both).unwrap();
    let runner = Arc::new(Mutex::new(Spy::new(Layer::Classic)));
    let seen = Arc::clone(&runner);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut spy = seen.lock().unwrap();
            let _ = serve(Class::Snapshot, &stream, &stream, &mut *spy);
        }
    });
    // The mount call is sent to the snapshot class (a mistake of the unit, or an attack).
    let mut client = SocketRunner::new(UnixConnect::new(&both, &both), WAIT);
    let at = PathBuf::from(format!("{MOUNTS}/x"));
    assert_eq!(
        client.mount(&snap_ref(), &at, mount_options(FsKind::Xfs)),
        Err(RunnerError::Failed)
    );
    assert_eq!(client.unmount(&at), Err(RunnerError::Failed));
    assert!(
        runner.lock().unwrap().inner.calls.is_empty(),
        "the runner of the snapshot class mounted"
    );
}
