//! The restore on a private bus: who is asking, what polkit is asked and when, and what is said back.
//! The class behind it is a machine of the test.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[macro_use]
mod restore_rig;

use std::sync::atomic::Ordering;

use restore_rig::{ID, Machine, SNAP, WANTED, asked, error_name, restore, rig, rig_that_counts};
use sysdeck_authz::{AuthError, testing::assert_told};
use sysdeck_backupd::restore_parts::{EntryRow, People, SnapshotRow};
use sysdeck_core::backups::{ACTION_BACKUPS_READ, ACTION_BACKUPS_RESTORE, BACKUPS_RESTORE_ROOT};

#[tokio::test(flavor = "multi_thread")]
async fn the_lists_are_read_with_the_right_to_read_and_say_when_they_are_cut() {
    let rig = rig(Machine::new(), Ok(()), None).await;
    let reply = call!(rig, "ListSnapshots", (true,)).unwrap();
    let (rows, truncated): (Vec<SnapshotRow>, bool) = reply.body().deserialize().unwrap();
    assert_eq!(
        (rows.len(), truncated, rows[0].3.as_str()),
        (1, true, "/home")
    );
    let reply = call!(rig, "ListTree", (SNAP, "/my docs", false)).unwrap();
    let (entries, cut, hidden): (Vec<EntryRow>, bool, u32) = reply.body().deserialize().unwrap();
    assert_eq!(
        (entries[0].0.as_str(), entries[0].3.as_str(), cut, hidden),
        ("folder", "a b", false, 2)
    );
    assert_eq!(
        asked(&rig),
        [
            (ACTION_BACKUPS_READ.to_owned(), true),
            (ACTION_BACKUPS_READ.to_owned(), false)
        ]
    );
    let policy = include_str!("../../../data/polkit/org.sysdeck.policy");
    assert_told(&rig.told, 0, &[], policy, ACTION_BACKUPS_READ);
    assert_told(&rig.told, 1, &[], policy, ACTION_BACKUPS_READ);
    assert_eq!(
        *rig.machine.asked_for_lists.lock().unwrap(),
        ["snapshots", "tree /my docs"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_is_for_the_caller_as_the_bus_says_and_the_counts_come_back() {
    let rig = rig(Machine::new(), Ok(()), None).await;
    let (counts, folder) = restore(&rig, SNAP, "/my docs/a b", ID).await.unwrap();
    assert_eq!((counts["files"], counts["bytes"], counts.len()), (3, 9, 10));
    assert_eq!(asked(&rig), [(ACTION_BACKUPS_RESTORE.to_owned(), false)]);
    assert_told(
        &rig.told,
        0,
        &[("path", "/my docs/a b"), ("snapshot", SNAP)],
        include_str!("../../../data/polkit/org.sysdeck.policy"),
        ACTION_BACKUPS_RESTORE,
    );
    let seen = rig.machine.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (seen[0].uid, seen[0].path.as_str(), seen[0].id.as_str()),
        (rig.uid, "/my docs/a b", ID)
    );
    assert_eq!(
        folder,
        format!("{BACKUPS_RESTORE_ROOT}/{}/{}", rig.uid, seen[0].run),
        "the folder is the one of this person and this run"
    );
    let line = rig.lines.0.lock().unwrap().join("\n");
    assert!(
        line.contains("backups restore") && line.contains("files 3 bytes 9"),
        "{line}"
    );
    assert!(
        !line.contains("my docs") && !line.contains("a b"),
        "no path in the journal: {line}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_is_not_a_person_is_refused_before_polkit_and_before_the_class() {
    let nobody = People {
        uids: 1..2,
        gids: 0..u32::MAX,
    };
    let rig = rig(Machine::new(), Ok(()), Some(nobody)).await;
    assert_eq!(
        restore(&rig, SNAP, "/", ID).await.unwrap_err(),
        "org.sysdeck.Backups1.Error.Refused"
    );
    assert!(asked(&rig).is_empty(), "polkit was not asked");
    assert!(rig.machine.seen.lock().unwrap().is_empty());
    let no_group = People {
        uids: rig.uid..rig.uid + 1,
        gids: 0..0,
    };
    let rig = self::rig(Machine::new(), Ok(()), Some(no_group)).await;
    assert_eq!(
        restore(&rig, SNAP, "/", ID).await.unwrap_err(),
        "org.sysdeck.Backups1.Error.Refused"
    );
    assert!(asked(&rig).is_empty() && rig.machine.seen.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_polkit_refuses_never_reaches_the_class_and_makes_no_run() {
    for refusal in [
        AuthError::NotAuthorized,
        AuthError::AuthenticationRequired,
        AuthError::Failed("x".into()),
    ] {
        let rig = rig_that_counts(Machine::new(), Err(refusal), None).await;
        let name = restore(&rig, SNAP, "/", ID).await.unwrap_err();
        assert!(
            name.contains("AccessDenied")
                || name.contains("AuthFailed")
                || name.contains("InteractiveAuthorizationRequired")
                || name.contains("could not check the authorization"),
            "{name}"
        );
        assert_eq!(asked(&rig), [(ACTION_BACKUPS_RESTORE.to_owned(), false)]);
        assert!(rig.machine.seen.lock().unwrap().is_empty());
    }
    assert_eq!(
        WANTED.load(Ordering::SeqCst),
        0,
        "no run was made for what was refused"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_a_request_that_fits_is_refused_before_anybody_is_asked() {
    let rig = rig_that_counts(Machine::new(), Ok(()), None).await;
    for (snapshot, path, id) in [
        ("short", "/", ID),
        (SNAP, "/", "x\nrestore run=00000000000000ab"),
        (&format!("{SNAP}\nsnapshots"), "/", ID),
        (SNAP, "relative", ID),
        (SNAP, "/a/../b", ID),
        (SNAP, "/a//b", ID),
        (SNAP, "/a\nb", ID),
        (&"A".repeat(64), "/", ID),
    ] {
        let name = restore(&rig, snapshot, path, id).await.unwrap_err();
        assert_eq!(
            name, "org.sysdeck.Backups1.Error.Refused",
            "{snapshot:?} {path:?} {id:?}"
        );
    }
    let bad_tree = call!(rig, "ListTree", ("nonsense", "/", false));
    assert_eq!(error_name(bad_tree), "org.sysdeck.Backups1.Error.Refused");
    assert!(asked(&rig).is_empty() && rig.machine.seen.lock().unwrap().is_empty());
    assert_eq!(WANTED.load(Ordering::SeqCst), 0);
}
