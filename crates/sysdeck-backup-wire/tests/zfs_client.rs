//! The protocol of the classes of ZFS, from the client: a run of the layer through the sockets, and
//! what the client does with a reply that is not what was asked.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
mod zfs_support;

use std::io;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use common::Script;
use sysdeck_backup_snap::{Copied, FakeCapture, Receipt, RunId, RunnerError};
use sysdeck_backup_wire::{
    Class, Connect, MAX_OURS, MAX_ZFS_REPLY, SocketZfs, UnixConnect, serve_zfs,
};
use sysdeck_backup_zfs::{Config, Cycle, FakeZfs, Limits, Request, ZfsRunner};
use zfs_support::{LINE, SNAP, dataset, name, snap, world};

/// Every call is a socket pair and a thread that serves it, as a class does with a connection.
struct Pairs {
    zfs: Arc<Mutex<FakeZfs>>,
    opened: Arc<Mutex<Vec<Class>>>,
}

impl Connect for Pairs {
    type Stream = UnixStream;

    fn open(&mut self, class: Class) -> io::Result<UnixStream> {
        self.opened.lock().unwrap().push(class);
        let (client, server) = UnixStream::pair()?;
        let zfs = Arc::clone(&self.zfs);
        thread::spawn(move || {
            let mut zfs = zfs.lock().unwrap();
            let _ = serve_zfs(class, &server, &server, &mut *zfs);
        });
        Ok(client)
    }
}

#[test]
fn a_whole_run_of_the_layer_goes_through_the_sockets_and_each_class_serves_its_own() {
    let zfs = Arc::new(Mutex::new(world()));
    let opened = Arc::new(Mutex::new(Vec::new()));
    let mut runner = SocketZfs::new(
        Pairs {
            zfs: Arc::clone(&zfs),
            opened: Arc::clone(&opened),
        },
        Duration::from_secs(5),
    );
    let mut capture = FakeCapture::new(0);
    capture.end = Ok(Copied::Snapshot(Receipt::new(&"a".repeat(64)).unwrap()));
    let config = Config {
        run_dir: PathBuf::from("/run/sysdeck-backup"),
        limits: Limits::default(),
    };
    let request = Request {
        dataset: dataset(),
        pin: 5,
        run: RunId::new(0xab),
        now: 1_800_000_000,
    };
    let report = Cycle {
        config: &config,
        runner: &mut runner,
        capture: &mut capture,
    }
    .run(&request);
    assert!(report.clean(), "{report:?}");
    assert!(zfs.lock().unwrap().snapshots().is_empty() && zfs.lock().unwrap().mounts().is_empty());
    let classes = opened.lock().unwrap().clone();
    let mounts: Vec<usize> = classes
        .iter()
        .enumerate()
        .filter(|(_, c)| **c == Class::ZfsMount)
        .map(|(n, _)| n)
        .collect();
    assert_eq!(
        mounts.len(),
        2,
        "one to mount and one to unmount: {classes:?}"
    );
    assert!(
        classes
            .iter()
            .all(|c| matches!(c, Class::ZfsSnapshot | Class::ZfsMount))
    );
}

fn runner_of(script: Script) -> SocketZfs<Script> {
    SocketZfs::new(script, Duration::from_millis(400))
}

#[test]
fn a_class_that_answers_what_was_not_asked_is_a_failure_and_not_an_answer() {
    let other = format!("OK dataset=tank/data name={SNAP} guid=9\n");
    let mut runner = runner_of(Script {
        reply: other.into_bytes(),
        hang: false,
    });
    assert_eq!(runner.create(&dataset(), &name()), Err(RunnerError::Failed));
    let other_name =
        "OK dataset=tank/home name=sysdeck-bak-20270115T080000Z-00000000000000ac guid=9\n";
    let mut runner = runner_of(Script {
        reply: other_name.as_bytes().to_vec(),
        hang: false,
    });
    assert_eq!(runner.create(&dataset(), &name()), Err(RunnerError::Failed));
    let rows = format!("OK count=1\nSNAP dataset=tank/data name={SNAP} guid=9\n");
    let mut runner = runner_of(Script {
        reply: rows.into_bytes(),
        hang: false,
    });
    assert_eq!(
        runner.ours(&dataset()),
        Err(RunnerError::Failed),
        "another dataset's rows"
    );
}

#[test]
fn what_is_not_a_reply_in_the_form_is_a_failure_and_a_kind_of_error_is_what_it_says() {
    for bad in [
        "",
        "OK",
        "OK\n\n",
        "nonsense\n",
        "OK count=1\n",
        "ERR\n",
        "ERR weird\n",
        "ERR failed extra\n",
    ] {
        let mut runner = runner_of(Script {
            reply: bad.as_bytes().to_vec(),
            hang: false,
        });
        assert!(runner.ours(&dataset()).is_err(), "{bad:?}");
    }
    for (word, why) in [
        ("failed", RunnerError::Failed),
        ("gone", RunnerError::Gone),
        ("busy", RunnerError::Busy),
        ("timedout", RunnerError::TimedOut),
    ] {
        let mut runner = runner_of(Script {
            reply: format!("ERR {word}\n").into_bytes(),
            hang: false,
        });
        assert_eq!(runner.hold(&snap(1)), Err(why));
    }
    let mut runner = runner_of(Script {
        reply: b"OK\n".to_vec(),
        hang: false,
    });
    assert_eq!(runner.hold(&snap(1)), Ok(()));
}

#[test]
fn a_class_that_does_not_answer_in_time_is_a_timeout_and_one_that_says_too_much_is_a_failure() {
    let mut runner = runner_of(Script {
        reply: Vec::new(),
        hang: true,
    });
    assert_eq!(
        runner.unmount(Path::new("/run/x")),
        Err(RunnerError::TimedOut)
    );
    let long = "x".repeat(MAX_ZFS_REPLY + 1);
    let mut runner = runner_of(Script {
        reply: long.into_bytes(),
        hang: false,
    });
    assert_eq!(runner.ours(&dataset()), Err(RunnerError::Failed));
}

#[test]
fn more_snapshots_of_ours_than_the_bound_are_not_listed() {
    let row = format!("SNAP dataset=tank/home name={SNAP} guid=9\n");
    for (count, ok) in [(MAX_OURS, true), (MAX_OURS + 1, false)] {
        let reply = format!("OK count={count}\n{}", row.repeat(count));
        let mut runner = runner_of(Script {
            reply: reply.into_bytes(),
            hang: false,
        });
        assert_eq!(runner.ours(&dataset()).is_ok(), ok, "{count}");
    }
}

#[test]
fn the_longest_reply_there_can_be_is_the_bound_and_no_more() {
    let name = "a".repeat(255);
    let longest = format!("SNAP dataset={name} name={SNAP} guid={}\n", u64::MAX);
    assert!(longest.len() <= 352);
    assert_eq!(MAX_ZFS_REPLY, "OK count=257\n".len() + 257 * 352);
}

#[test]
fn the_classes_of_zfs_have_names_and_sockets_that_are_only_there_if_they_were_given() {
    assert_eq!(Class::parse("zfs-snapshot"), Some(Class::ZfsSnapshot));
    assert_eq!(Class::parse("zfs-mount"), Some(Class::ZfsMount));
    assert_eq!(Class::parse("zfs"), None);
    let dir = sysdeck_testutil::TempDir::new("zfs-sockets");
    let (a, b, c, d) = (
        dir.path().join("a.sock"),
        dir.path().join("b.sock"),
        dir.path().join("c.sock"),
        dir.path().join("d.sock"),
    );
    let _keep = [&a, &b, &c, &d].map(|p| UnixListener::bind(p).unwrap());
    let mut plain = UnixConnect::new(&a, &b);
    assert!(plain.open(Class::Snapshot).is_ok() && plain.open(Class::Mount).is_ok());
    assert_eq!(
        plain.open(Class::ZfsSnapshot).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        plain.open(Class::ZfsMount).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    let mut both = UnixConnect::new(&a, &b).with_zfs(&c, &d);
    assert!(both.open(Class::ZfsSnapshot).is_ok() && both.open(Class::ZfsMount).is_ok());
}

/// A way out that is closed: the client went away before the reply.
struct Closed;

impl io::Write for Closed {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_client_that_is_gone_when_the_class_answers_does_not_undo_what_was_done_and_the_sweep_has_it() {
    let mut zfs = world();
    let line = format!("zcreate {LINE}\n");
    let result = serve_zfs(Class::ZfsSnapshot, line.as_bytes(), Closed, &mut zfs);
    assert!(result.is_err(), "the reply could not be written");
    assert_eq!(
        zfs.snapshots().len(),
        1,
        "the snapshot was made; it is marked and the sweep finds it"
    );
    assert_eq!(zfs.ours(&dataset()).unwrap().len(), 1);
}

#[test]
fn each_way_a_dataset_can_be_mounted_is_read_back_as_it_was_said() {
    for (word, canmount) in [
        ("on", sysdeck_backup_zfs::CanMount::On),
        ("noauto", sysdeck_backup_zfs::CanMount::Noauto),
        ("off", sysdeck_backup_zfs::CanMount::Off),
    ] {
        let reply =
            format!("OK filesystem=1 guid=5 available=9 canmount={word} encrypted=1 key=0\n");
        let mut runner = runner_of(Script {
            reply: reply.into_bytes(),
            hang: false,
        });
        let found = runner.inspect(&dataset()).unwrap();
        assert_eq!(found.canmount, canmount, "{word}");
        assert!(found.filesystem && found.encrypted && !found.key_loaded);
        assert_eq!((found.guid, found.available), (5, 9));
    }
    let bad = "OK filesystem=1 guid=5 available=9 canmount=maybe encrypted=0 key=0\n";
    let mut runner = runner_of(Script {
        reply: bad.as_bytes().to_vec(),
        hang: false,
    });
    assert_eq!(runner.inspect(&dataset()), Err(RunnerError::Failed));
}
