//! The client of the class stopping a restore: it closes the way in which the class is spoken to and
//! waits, for a little, for the class to be gone; and it hears what was whole.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{RestoreCounts, RestoreFailure, RestoreRequest, encode_reply};
use sysdeck_backupd::restores::{Cancel, Cause, LocalRestores, Restores, Told};
use sysdeck_backupd::runs::Unreachable;
use sysdeck_testutil::TempDir;
use tokio::sync::Notify;

fn request() -> RestoreRequest {
    RestoreRequest {
        run: RunId::new(7),
        snapshot: "a".repeat(64),
        id: "b".repeat(64),
        uid: 1000,
        gid: 100,
        path: "/".into(),
    }
}

fn quiet() -> Told {
    Arc::new(|_| {})
}

/// A class that reads the request and then does `act`, which is told whether the other end closed its
/// writing side (a read that gives nothing) by the stream.
fn class(act: impl FnOnce(&mut UnixStream) + Send + 'static) -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new("cancel");
    let socket = dir.path().join("restore.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut asked = [0u8; 512];
        let _ = stream.read(&mut asked);
        act(&mut stream);
    });
    (dir, socket)
}

/// Waits until the other end has closed its writing side, as a class that was told to stop sees it.
fn until_hung_up(stream: &mut UnixStream) -> bool {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut byte = [0u8; 1];
    matches!(stream.read(&mut byte), Ok(0))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_closes_the_way_in_and_ends_when_the_class_is_gone() {
    let saw = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&saw);
    let (_dir, socket) = class(move |stream| {
        seen.store(until_hung_up(stream), Ordering::SeqCst);
        // Gone: the stream is dropped, which closes it.
    });
    let cancel: Cancel = Arc::default();
    let local = LocalRestores::at(&socket);
    let stopper = Arc::clone(&cancel);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        stopper.notify_one();
    });
    let began = Instant::now();
    assert_eq!(
        local.restore(&request(), quiet(), cancel).await,
        Err(Unreachable)
    );
    assert!(began.elapsed() < Duration::from_secs(3));
    assert!(
        saw.load(Ordering::SeqCst),
        "the class saw the other end give up"
    );
    assert_eq!(local.last_cause(), Some(Cause::Closed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_that_was_whole_when_it_was_told_to_stop_is_heard_as_whole() {
    let (_dir, socket) = class(|stream| {
        assert!(until_hung_up(stream));
        stream
            .write_all(
                encode_reply(&Ok(RestoreCounts {
                    files: 4,
                    ..RestoreCounts::default()
                }))
                .as_bytes(),
            )
            .unwrap();
    });
    let cancel: Cancel = Arc::default();
    cancel.notify_one();
    let counts = LocalRestores::at(&socket)
        .restore(&request(), quiet(), cancel)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(counts.files, 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_class_that_does_not_go_is_waited_for_only_so_long() {
    let (_dir, socket) = class(|stream| {
        assert!(until_hung_up(stream));
        thread::sleep(Duration::from_secs(3));
    });
    let cancel: Cancel = Arc::default();
    cancel.notify_one();
    let local = LocalRestores::at(&socket).with_cancel_wait(Duration::from_millis(300));
    let began = Instant::now();
    assert_eq!(
        local.restore(&request(), quiet(), cancel).await,
        Ok(Err(RestoreFailure::Failed)),
        "not a cancel that was confirmed"
    );
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(local.last_cause(), Some(Cause::TooSlow));
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_stopping_it_never_stops_it_and_the_progress_goes_on_being_heard() {
    let (_dir, socket) = class(|stream| {
        stream.write_all(b"PROGRESS files=1 bytes=1\n").unwrap();
        thread::sleep(Duration::from_millis(200));
        stream
            .write_all(encode_reply(&Ok(RestoreCounts::default())).as_bytes())
            .unwrap();
    });
    let heard = Arc::new(Mutex::new(0usize));
    let told: Told = {
        let heard = Arc::clone(&heard);
        Arc::new(move |_| *heard.lock().unwrap() += 1)
    };
    // A notice that is never sent: the restore is not stopped by being asked to wait for one.
    let never: Cancel = Arc::new(Notify::new());
    let answer = LocalRestores::at(&socket)
        .restore(&request(), told, never)
        .await;
    assert!(answer.unwrap().is_ok());
    assert_eq!(*heard.lock().unwrap(), 1);
}
