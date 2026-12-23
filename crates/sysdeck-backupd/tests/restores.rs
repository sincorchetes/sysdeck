//! The client of the class that restores, against the real server of the wire on a socket of a test:
//! the answers, the failures and the waits.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod restores_support;

use std::sync::atomic::Ordering;
use std::time::Duration;

use restores_support::{class, never, quiet, request, tree_request};
use sysdeck_backup_wire::RestoreFailure;
use sysdeck_backupd::restores::{LocalRestores, Restores};
use sysdeck_backupd::runs::Unreachable;
use sysdeck_testutil::TempDir;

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
