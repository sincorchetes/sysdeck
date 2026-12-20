//! The client of the class that restores, against the real server of the wire on a socket of a test:
//! the answers, the failures, the waits, and that it never closes its end before it has the answer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{
    Kind, Progress, RestoreCounts, RestoreFailure, RestoreRequest, Restorer, SnapshotRow,
    Snapshots, Tree, TreeRequest, TreeRow, serve_restore,
};
use sysdeck_backupd::restores::{Cancel, LocalRestores, Restores, Told};
use sysdeck_backupd::runs::Unreachable;
use sysdeck_testutil::TempDir;

struct Fake {
    delay: Duration,
    seen: Arc<Mutex<Vec<String>>>,
    answer: Result<(), RestoreFailure>,
}

impl Restorer for Fake {
    fn restore(
        &mut self,
        request: &RestoreRequest,
        _: &mut dyn FnMut(Progress),
    ) -> Result<RestoreCounts, RestoreFailure> {
        self.seen
            .lock()
            .unwrap()
            .push(format!("restore {}", request.path));
        thread::sleep(self.delay);
        self.answer.map(|()| RestoreCounts {
            files: 3,
            bytes: 9,
            ..RestoreCounts::default()
        })
    }

    fn snapshots(&mut self) -> Result<Snapshots, RestoreFailure> {
        self.seen.lock().unwrap().push("snapshots".into());
        self.answer.map(|()| Snapshots {
            rows: vec![SnapshotRow {
                id: "a".repeat(64),
                time: 1_800_000_000,
                host: "a host".into(),
                path: "/home".into(),
                paths: 1,
            }],
            truncated: false,
        })
    }

    fn tree(&mut self, request: &TreeRequest) -> Result<Tree, RestoreFailure> {
        self.seen
            .lock()
            .unwrap()
            .push(format!("tree {}", request.path));
        self.answer.map(|()| Tree {
            rows: vec![TreeRow {
                kind: Kind::File,
                size: 5,
                id: Some("c".repeat(64)),
                name: "a b".into(),
            }],
            truncated: false,
            hidden: 0,
        })
    }
}

struct Class {
    _dir: TempDir,
    socket: std::path::PathBuf,
    seen: Arc<Mutex<Vec<String>>>,
    gave_up: Arc<AtomicBool>,
}

/// A class on a socket that serves `connections` connections and then ends.
fn class(delay: Duration, answer: Result<(), RestoreFailure>, connections: usize) -> Class {
    let dir = TempDir::new("restores");
    let socket = dir.path().join("restore.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let (seen, gave_up) = (
        Arc::new(Mutex::new(Vec::new())),
        Arc::new(AtomicBool::new(false)),
    );
    let (log, flag) = (Arc::clone(&seen), Arc::clone(&gave_up));
    thread::spawn(move || {
        for stream in listener.incoming().take(connections).flatten() {
            let mut fake = Fake {
                delay,
                seen: Arc::clone(&log),
                answer,
            };
            let flag = Arc::clone(&flag);
            thread::spawn(move || {
                let _ = serve_restore(&stream, &mut fake, move || {
                    flag.store(true, Ordering::SeqCst)
                });
            });
        }
    });
    Class {
        _dir: dir,
        socket,
        seen,
        gave_up,
    }
}

/// Nobody stops it.
fn never() -> Cancel {
    Arc::default()
}

/// Nobody listens to the progress.
fn quiet() -> Told {
    Arc::new(|_| {})
}

fn request() -> RestoreRequest {
    RestoreRequest {
        run: RunId::new(7),
        snapshot: "a".repeat(64),
        id: "b".repeat(64),
        uid: 1000,
        gid: 100,
        path: "/my docs".into(),
    }
}

fn tree_request() -> TreeRequest {
    TreeRequest {
        snapshot: "a".repeat(64),
        path: "/my docs".into(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_lists_and_the_restore_are_what_the_class_says() {
    let class = class(Duration::ZERO, Ok(()), 3);
    let local = LocalRestores::at(&class.socket);
    let snaps = local.snapshots().await.unwrap().unwrap();
    assert_eq!(
        (snaps.rows.len(), snaps.rows[0].host.as_str()),
        (1, "a host")
    );
    let tree = local.tree(&tree_request()).await.unwrap().unwrap();
    assert_eq!(tree.rows[0].name, "a b");
    let counts = local
        .restore(&request(), quiet(), never())
        .await
        .unwrap()
        .unwrap();
    assert_eq!((counts.files, counts.bytes), (3, 9));
    assert_eq!(
        *class.seen.lock().unwrap(),
        ["snapshots", "tree /my docs", "restore /my docs"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_class_refuses_comes_as_its_word_and_is_not_a_class_that_is_not_there() {
    let class = class(Duration::ZERO, Err(RestoreFailure::Busy), 3);
    let local = LocalRestores::at(&class.socket);
    assert_eq!(local.snapshots().await, Ok(Err(RestoreFailure::Busy)));
    assert_eq!(
        local.tree(&tree_request()).await,
        Ok(Err(RestoreFailure::Busy))
    );
    assert_eq!(
        local.restore(&request(), quiet(), never()).await,
        Ok(Err(RestoreFailure::Busy))
    );
    let nobody = TempDir::new("restores-none");
    let absent = LocalRestores::at(nobody.path().join("no.sock"));
    assert_eq!(absent.snapshots().await, Err(Unreachable));
    assert_eq!(
        absent.restore(&request(), quiet(), never()).await,
        Err(Unreachable)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_connection_is_not_closed_on_this_side_while_the_class_works() {
    let class = class(Duration::from_millis(400), Ok(()), 1);
    let local = LocalRestores::at(&class.socket);
    assert!(
        local
            .restore(&request(), quiet(), never())
            .await
            .unwrap()
            .is_ok()
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        !class.gave_up.load(Ordering::SeqCst),
        "the class took the end of the connection for a cancel"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_class_that_does_not_answer_in_time_is_unreachable_and_not_waited_for_ever() {
    let class = class(Duration::from_secs(3), Ok(()), 1);
    let local = LocalRestores::at(&class.socket)
        .with_waits(Duration::from_millis(200), Duration::from_millis(200));
    let began = std::time::Instant::now();
    assert_eq!(
        local.restore(&request(), quiet(), never()).await,
        Err(Unreachable)
    );
    assert!(began.elapsed() < Duration::from_secs(2));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_what_was_asked_or_is_too_long_is_not_an_answer() {
    let dir = TempDir::new("restores-bad");
    let socket = dir.path().join("bad.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    thread::spawn(move || {
        use std::io::Write;
        for (n, stream) in listener.incoming().take(4).flatten().enumerate() {
            let mut stream = stream;
            let said: Vec<u8> = match n {
                0 => b"nonsense\n".to_vec(),
                1 => b"OK count=1 truncated=0\n".to_vec(),
                2 => vec![b'x'; 5_000_000],
                _ => b"OK folders=1".to_vec(),
            };
            let _ = sysdeck_backup_wire::read_line(&stream);
            let _ = stream.write_all(&said);
        }
    });
    let local =
        LocalRestores::at(&socket).with_waits(Duration::from_secs(5), Duration::from_secs(5));
    assert_eq!(local.snapshots().await, Err(Unreachable), "not a reply");
    assert_eq!(local.snapshots().await, Err(Unreachable), "a row short");
    assert_eq!(
        local.snapshots().await,
        Err(Unreachable),
        "more than a reply may be"
    );
    assert_eq!(
        local.restore(&request(), quiet(), never()).await,
        Err(Unreachable),
        "no end of line"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_is_believed_up_to_the_limit_and_not_a_byte_beyond() {
    let said = "OK count=0 truncated=0\n";
    let serve = |connections: usize| {
        let dir = TempDir::new("restores-edge");
        let socket = dir.path().join("edge.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        thread::spawn(move || {
            use std::io::Write;
            for stream in listener.incoming().take(connections).flatten() {
                let mut stream = stream;
                let _ = sysdeck_backup_wire::read_line(&stream);
                let _ = stream.write_all(said.as_bytes());
            }
        });
        (dir, socket)
    };
    let (_dir, socket) = serve(2);
    let exact = LocalRestores::at(&socket).with_list_most(said.len());
    assert!(
        exact.snapshots().await.unwrap().unwrap().rows.is_empty(),
        "the whole of a reply that is as long as the limit"
    );
    let short = LocalRestores::at(&socket).with_list_most(said.len() - 1);
    assert_eq!(
        short.snapshots().await,
        Err(Unreachable),
        "one byte more than it is believed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn each_way_the_class_can_fail_to_answer_is_told_apart_in_the_journal() {
    use sysdeck_backupd::restores::Cause;
    let dir = TempDir::new("restores-causes");
    let none = LocalRestores::at(dir.path().join("none.sock"));
    assert_eq!(none.last_cause(), None);
    assert_eq!(none.snapshots().await, Err(Unreachable));
    assert_eq!(none.last_cause(), Some(Cause::NotListening));

    let socket = dir.path().join("odd.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    thread::spawn(move || {
        use std::io::Write;
        for (n, stream) in listener.incoming().take(5).flatten().enumerate() {
            let mut stream = stream;
            let _ = sysdeck_backup_wire::read_line(&stream);
            match n {
                0 => {
                    let _ = stream.write_all(b"nonsense\n");
                }
                1 => {
                    let _ = stream.write_all(&vec![b'x'; 7_000_000]);
                }
                2 => {
                    let _ = stream.write_all(b"OK folders=1");
                }
                3 => thread::sleep(Duration::from_secs(2)),
                _ => {}
            }
        }
    });
    let local = LocalRestores::at(&socket)
        .with_waits(Duration::from_millis(300), Duration::from_millis(300));
    assert_eq!(local.snapshots().await, Err(Unreachable));
    assert_eq!(local.last_cause(), Some(Cause::NotProtocol));
    assert_eq!(local.snapshots().await, Err(Unreachable));
    assert_eq!(local.last_cause(), Some(Cause::TooLong));
    assert_eq!(
        local.restore(&request(), quiet(), never()).await,
        Err(Unreachable)
    );
    assert_eq!(local.last_cause(), Some(Cause::Closed));
    assert_eq!(
        local.restore(&request(), quiet(), never()).await,
        Err(Unreachable)
    );
    assert_eq!(local.last_cause(), Some(Cause::TooSlow));
}

#[test]
fn every_cause_has_its_own_words() {
    use sysdeck_backupd::restores::Cause;
    let all = [
        Cause::NoConnection,
        Cause::NotListening,
        Cause::Closed,
        Cause::TooSlow,
        Cause::Broken,
        Cause::TooLong,
        Cause::NotProtocol,
    ];
    let mut words: Vec<&str> = all.iter().map(|c| c.words()).collect();
    assert!(words.iter().all(|w| w.len() > 8 && w.len() < 60));
    words.sort_unstable();
    words.dedup();
    assert_eq!(words.len(), all.len());
}

/// The methods of the bus run on the executor of zbus, which has no reactor of tokio: the client has to
/// work from there (a service that panicked on its first call showed it in a VM).
#[tokio::test(flavor = "multi_thread")]
async fn the_client_works_from_an_executor_that_is_not_tokios() {
    let class = class(Duration::ZERO, Ok(()), 3);
    let local = LocalRestores::at(&class.socket);
    let (list, counts) = std::thread::spawn(move || {
        zbus::block_on(async {
            (
                local.snapshots().await.unwrap().unwrap().rows.len(),
                local
                    .restore(&request(), quiet(), never())
                    .await
                    .unwrap()
                    .unwrap()
                    .files,
            )
        })
    })
    .join()
    .unwrap();
    assert_eq!((list, counts), (1, 3));
}
