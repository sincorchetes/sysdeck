//! The protocol of the classes of Btrfs, from the client: a run of the layer through the sockets, and
//! what the client does with a reply that is not what was asked.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod btrfs_support;
mod common;

use std::io;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use btrfs_support::*;
use common::Script;
use sysdeck_backup_btrfs::{BtrfsRunner, Config, Cycle, FakeBtrfs, Limits, Request};
use sysdeck_backup_snap::{Copied, FakeCapture, Receipt, RunId, RunnerError};
use sysdeck_backup_wire::{Class, Connect, SocketBtrfs, serve_btrfs};

/// Every call is a socket pair and a thread that serves it, as a class does with a connection.
struct Pairs {
    btrfs: Arc<Mutex<FakeBtrfs>>,
    opened: Arc<Mutex<Vec<Class>>>,
}

impl Connect for Pairs {
    type Stream = UnixStream;

    fn open(&mut self, class: Class) -> io::Result<UnixStream> {
        self.opened.lock().unwrap().push(class);
        let (client, server) = UnixStream::pair()?;
        let btrfs = Arc::clone(&self.btrfs);
        thread::spawn(move || {
            let mut btrfs = btrfs.lock().unwrap();
            let _ = serve_btrfs(class, &server, &server, &mut *btrfs);
        });
        Ok(client)
    }
}

#[test]
fn a_whole_run_of_the_layer_goes_through_the_sockets_and_each_class_serves_its_own() {
    let btrfs = Arc::new(Mutex::new(world()));
    let opened = Arc::new(Mutex::new(Vec::new()));
    let mut runner = SocketBtrfs::new(
        Pairs {
            btrfs: Arc::clone(&btrfs),
            opened: Arc::clone(&opened),
        },
        Duration::from_secs(5),
    );
    let mut capture = FakeCapture::new(0);
    capture.end = Ok(Copied::Snapshot(Receipt::new(&"a".repeat(64)).unwrap()));
    let config = Config {
        run_dir: PathBuf::from("/run/sysdeck-backup-mnt"),
        limits: Limits::default(),
    };
    let request = Request {
        fs: fs(),
        subvolume: subvolume(),
        pin: uuid(HOME),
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
    {
        let btrfs = btrfs.lock().unwrap();
        assert!(btrfs.snapshots().is_empty() && btrfs.mounts().is_empty());
    }
    let classes = opened.lock().unwrap().clone();
    let mounts = classes.iter().filter(|c| **c == Class::BtrfsMount).count();
    // The top level is let go before the copy and mounted again after it (finding A-32 of the
    // audit of 2026-12-29), which are two connections more.
    assert_eq!(
        mounts, 6,
        "the top level, the snapshot, the two to let them go, and the top let go and mounted \
         again around the copy: {classes:?}"
    );
    assert!(
        classes
            .iter()
            .all(|c| matches!(c, Class::BtrfsSnapshot | Class::BtrfsMount))
    );
}

fn runner_of(script: Script) -> SocketBtrfs<Script> {
    SocketBtrfs::new(script, Duration::from_millis(400))
}

fn says(reply: &str) -> SocketBtrfs<Script> {
    runner_of(Script {
        reply: reply.as_bytes().to_vec(),
        hang: false,
    })
}

#[test]
fn a_class_that_answers_what_was_not_asked_is_a_failure_and_not_an_answer() {
    let other_fs = "11111111-2222-3333-4444-555555555555";
    let other_name = "sysdeck-bak-20270115T080000Z-00000000000000ac";
    let cases = [
        format!("OK fs={other_fs} name={NAME} id=9 uuid={SNAPU} parent={HOME}\n"),
        format!("OK fs={FS} name={other_name} id=9 uuid={SNAPU} parent={HOME}\n"),
        format!("OK fs={FS} name={NAME} id=9 uuid={SNAPU} parent={SNAPU}\n"),
    ];
    for reply in cases {
        let mut runner = says(&reply);
        let made = runner.create(&top(), &fs(), &subvolume(), &pin(), &name());
        assert_eq!(made, Err(RunnerError::Failed), "{reply}");
    }
    let mut ok = says(&format!(
        "OK fs={FS} name={NAME} id=9 uuid={SNAPU} parent={HOME}\n"
    ));
    let made = ok
        .create(&top(), &fs(), &subvolume(), &pin(), &name())
        .unwrap();
    assert_eq!((made.id, made.parent), (9, uuid(HOME)));
    let rows = format!(
        "OK count=1\nSNAP fs=11111111-2222-3333-4444-555555555555 name={NAME} id=9 uuid={SNAPU} parent={HOME}\n"
    );
    assert_eq!(
        says(&rows).ours(&top(), &fs()),
        Err(RunnerError::Failed),
        "another file system's rows"
    );
    let outside = "OK count=1\nMNT run=00000000000000ab top=1 at=/elsewhere/00000000000000ab-top\n";
    assert_eq!(
        says(outside).mounted(Path::new("/run/sysdeck-backup-mnt")),
        Err(RunnerError::Failed),
        "a mount that is not under the folder that was asked about"
    );
    let deeper = "OK count=1\nMNT run=00000000000000ab top=1 at=/run/sysdeck-backup-mnt/a/00000000000000ab\n";
    assert!(
        says(deeper)
            .mounted(Path::new("/run/sysdeck-backup-mnt"))
            .is_err()
    );
    let inside = "OK count=1\nMNT run=00000000000000ab top=1 at=/run/sysdeck-backup-mnt/00000000000000ab-top\n";
    let found = says(inside)
        .mounted(Path::new("/run/sysdeck-backup-mnt"))
        .unwrap();
    assert_eq!((found[0].run, found[0].top), (RunId::new(0xab), true));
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
        assert!(says(bad).ours(&top(), &fs()).is_err(), "{bad:?}");
        assert!(says(bad).mounted(Path::new("/run/x")).is_err(), "{bad:?}");
    }
    for (word, why) in [
        ("failed", RunnerError::Failed),
        ("gone", RunnerError::Gone),
        ("busy", RunnerError::Busy),
        ("timedout", RunnerError::TimedOut),
    ] {
        let mut runner = says(&format!("ERR {word}\n"));
        assert_eq!(runner.destroy(&top(), &snap(1)), Err(why));
    }
    assert_eq!(says("OK\n").destroy(&top(), &snap(1)), Ok(()));
    assert_eq!(says("OK\n").unmount(&at()), Ok(()));
    assert_eq!(says("OK\n").mount_top(&fs(), &top()), Ok(()));
    assert_eq!(says("OK\n").mount_snapshot(&top(), &snap(1), &at()), Ok(()));
}
