//! The client of the class hears the progress that comes before the reply, and does not believe more
//! of it than a class that behaves would say.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{
    Progress, RestoreCounts, RestoreFailure, RestoreRequest, Restorer, encode_reply,
    serve_restore_telling,
};
use sysdeck_backupd::restores::{Cause, LocalRestores, Restores, Told};
use sysdeck_backupd::runs::Unreachable;
use sysdeck_testutil::TempDir;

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

/// A class on a socket that, for the one connection, reads the request and then does `act`.
fn raw(act: impl FnOnce(&mut UnixStream) + Send + 'static) -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new("progress");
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

fn heard() -> (Told, Arc<Mutex<Vec<Progress>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let told = {
        let log = Arc::clone(&log);
        Arc::new(move |p| log.lock().unwrap().push(p)) as Told
    };
    (told, log)
}

struct Telling(u64);

impl Restorer for Telling {
    fn restore(
        &mut self,
        _: &RestoreRequest,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<RestoreCounts, RestoreFailure> {
        for n in 1..=self.0 {
            progress(Progress {
                files: n,
                bytes: n * 10,
            });
        }
        Ok(RestoreCounts {
            files: self.0,
            ..RestoreCounts::default()
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_progress_is_heard_in_order_and_the_reply_ends_it() {
    let dir = TempDir::new("progress");
    let socket = dir.path().join("restore.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        // Told every time that it is let: the time between is zero.
        let mut telling = Telling(4);
        serve_restore_telling(&stream, &mut telling, Duration::ZERO, || {}).unwrap();
    });
    let (told, log) = heard();
    let counts = LocalRestores::at(&socket)
        .restore(&request(), told, Arc::default())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(counts.files, 4);
    let got = log.lock().unwrap().clone();
    assert!(!got.is_empty() && got.len() <= 4, "{got:?}");
    assert!(got.windows(2).all(|w| w[0].files < w[1].files), "{got:?}");
    assert!(got.iter().all(|p| p.bytes == p.files * 10));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_class_that_says_no_progress_is_heard_as_before() {
    let (_dir, socket) = raw(|stream| {
        stream
            .write_all(encode_reply(&Ok(RestoreCounts::default())).as_bytes())
            .unwrap();
    });
    let (told, log) = heard();
    let answer = LocalRestores::at(&socket)
        .restore(&request(), told, Arc::default())
        .await;
    assert!(answer.unwrap().is_ok());
    assert!(log.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn progress_that_is_not_progress_is_not_the_class() {
    for bad in [
        "PROGRESS files=x bytes=1\n",
        "PROGRESS files=1\n",
        "PROGRESS files=1 bytes=1 extra=1\n",
        "PROGRESS\n",
    ] {
        let (_dir, socket) = raw(move |stream| stream.write_all(bad.as_bytes()).unwrap());
        let (told, log) = heard();
        let local = LocalRestores::at(&socket);
        assert_eq!(
            local.restore(&request(), told, Arc::default()).await,
            Err(Unreachable),
            "{bad:?}"
        );
        assert_eq!(local.last_cause(), Some(Cause::NotProtocol), "{bad:?}");
        assert!(log.lock().unwrap().is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_class_that_never_stops_telling_is_not_believed_for_ever() {
    let (_dir, socket) = raw(|stream| {
        let line = "PROGRESS files=1 bytes=1\n".repeat(1000);
        for _ in 0..101 {
            if stream.write_all(line.as_bytes()).is_err() {
                return;
            }
        }
    });
    let (told, log) = heard();
    let local = LocalRestores::at(&socket);
    assert_eq!(
        local.restore(&request(), told, Arc::default()).await,
        Err(Unreachable)
    );
    assert_eq!(local.last_cause(), Some(Cause::TooLong));
    assert_eq!(
        log.lock().unwrap().len(),
        100_000,
        "and not one more was heard"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_longer_than_a_line_may_be_is_too_long() {
    let (_dir, socket) = raw(|stream| {
        let _ = stream.write_all(&vec![b'P'; 5000]);
    });
    let (told, _log) = heard();
    let local = LocalRestores::at(&socket);
    assert_eq!(
        local.restore(&request(), told, Arc::default()).await,
        Err(Unreachable)
    );
    assert_eq!(local.last_cause(), Some(Cause::TooLong));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_time_is_for_the_whole_restore_and_not_for_each_line() {
    let (_dir, socket) = raw(|stream| {
        for _ in 0..40 {
            if stream.write_all(b"PROGRESS files=1 bytes=1\n").is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    });
    let (told, _log) = heard();
    let local =
        LocalRestores::at(&socket).with_waits(Duration::from_secs(5), Duration::from_millis(400));
    let began = Instant::now();
    assert_eq!(
        local.restore(&request(), told, Arc::default()).await,
        Err(Unreachable)
    );
    assert_eq!(local.last_cause(), Some(Cause::TooSlow));
    assert!(
        began.elapsed() < Duration::from_millis(1500),
        "{:?}",
        began.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_class_that_closes_after_some_progress_is_closed() {
    let (_dir, socket) = raw(|stream| {
        stream.write_all(b"PROGRESS files=1 bytes=1\n").unwrap();
    });
    let (told, log) = heard();
    let local = LocalRestores::at(&socket);
    assert_eq!(
        local.restore(&request(), told, Arc::default()).await,
        Err(Unreachable)
    );
    assert_eq!(local.last_cause(), Some(Cause::Closed));
    assert_eq!(log.lock().unwrap().len(), 1);
}
