//! What the client of the class that restores says when it gets no answer, or one that is not.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod restores_support;

use std::os::unix::net::UnixListener;
use std::thread;
use std::time::Duration;

use restores_support::{class, never, quiet, request};
use sysdeck_backupd::restores::{LocalRestores, Restores};
use sysdeck_backupd::runs::Unreachable;
use sysdeck_testutil::TempDir;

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
