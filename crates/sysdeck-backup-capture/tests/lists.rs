//! What the class says when it is asked to list, on a fake repository: the order, the cut, what each
//! row holds, what it refuses, and that it asks nothing of the place where restores are made.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use sysdeck_backup_capture::{People, RepoRestorer};
use sysdeck_backup_repo::{
    BackupSpec, FakeRepository, Password, Record, RepoId, Repository, SnapshotId, SourceRoot,
};
use sysdeck_backup_wire::{
    Kind, MAX_ENTRIES, MAX_SNAPSHOTS, RestoreFailure, Restorer, TreeRequest,
};
use sysdeck_testutil::TempDir;

fn restorer(repo: FakeRepository, root: &Path) -> RepoRestorer<FakeRepository> {
    let pinned = repo.pin().id;
    RepoRestorer::new(
        repo,
        pinned,
        root,
        People {
            uids: 1..2,
            gids: 1..2,
            except: vec![],
        },
    )
}

fn snapshot(repo: &mut FakeRepository, records: &[(&str, Record)], recorded: &str) -> SnapshotId {
    let source = SourceRoot::new("/work/data").unwrap();
    repo.seed_records(&source, records);
    let spec = BackupSpec::new(source).stored_as(SourceRoot::new(recorded).unwrap());
    repo.backup(&spec).unwrap().id
}

fn fake() -> FakeRepository {
    FakeRepository::init(&Password::new("pw".into()).unwrap())
}

fn tree(snapshot: &SnapshotId, path: &str) -> TreeRequest {
    TreeRequest {
        snapshot: snapshot.as_str().to_owned(),
        path: path.to_owned(),
    }
}

#[test]
fn the_snapshots_come_newest_first_with_where_each_was_made_from() {
    let mut repo = fake();
    let first = snapshot(&mut repo, &[("a", Record::file(b"1"))], "/home");
    let second = snapshot(&mut repo, &[("a", Record::file(b"2"))], "/data");
    let nowhere = TempDir::new("lists-no-root");
    let mut class = restorer(repo, &nowhere.path().join("not-there"));
    let list = class.snapshots().unwrap();
    assert!(!list.truncated);
    let seen: Vec<(&str, &str)> = list
        .rows
        .iter()
        .map(|r| (r.id.as_str(), r.path.as_str()))
        .collect();
    assert_eq!(
        seen,
        [(second.as_str(), "/data"), (first.as_str(), "/home")]
    );
    assert!(list.rows[0].time > list.rows[1].time && list.rows[0].paths == 1);
    assert_eq!(list.rows[0].host, "fake-host");
    assert!(
        !nowhere.path().join("not-there").exists(),
        "a list makes nothing and opens nothing of the place of the restores"
    );
}

#[test]
fn more_snapshots_than_a_reply_may_hold_are_cut_to_the_newest_and_say_so() {
    let mut repo = fake();
    let mut ids = Vec::new();
    for n in 0..=MAX_SNAPSHOTS {
        ids.push(snapshot(
            &mut repo,
            &[("a", Record::file(&n.to_le_bytes()))],
            "/home",
        ));
    }
    let mut class = restorer(repo, Path::new("/nonexistent"));
    let list = class.snapshots().unwrap();
    assert_eq!((list.rows.len(), list.truncated), (MAX_SNAPSHOTS, true));
    assert_eq!(
        list.rows[0].id,
        ids.last().unwrap().as_str(),
        "the newest is first"
    );
    assert!(
        list.rows.iter().all(|r| r.id != ids[0].as_str()),
        "the oldest is the one left out"
    );
}

#[test]
fn a_folder_lists_its_entries_with_the_kind_the_size_and_what_confirms_a_restore() {
    let mut repo = fake();
    let id = snapshot(
        &mut repo,
        &[
            ("top/a b.txt", Record::file(b"hello")),
            ("top/sub/x", Record::file(b"x")),
            ("top/l", Record::symlink("a b.txt")),
            ("top/dev", Record::special()),
            ("top/../up", Record::file(b"hidden")),
        ],
        "/",
    );
    let mut class = restorer(repo, Path::new("/nonexistent"));
    let list = class.tree(&tree(&id, "/top")).unwrap();
    let seen: Vec<(&str, Kind, u64, bool)> = list
        .rows
        .iter()
        .map(|r| (r.name.as_str(), r.kind, r.size, r.id.is_some()))
        .collect();
    assert_eq!(
        seen,
        [
            ("a b.txt", Kind::File, 5, true),
            ("dev", Kind::Special, 0, false),
            ("l", Kind::Link, 0, false),
            ("sub", Kind::Folder, 0, true),
        ]
    );
    assert_eq!(
        (list.truncated, list.hidden),
        (false, 1),
        "the name with `..` is hidden and counted"
    );
    let top = class.tree(&tree(&id, "/")).unwrap();
    assert!(
        top.rows
            .iter()
            .any(|r| r.name == "top" && r.kind == Kind::Folder)
    );
}

#[test]
fn a_folder_with_more_than_the_limit_is_cut_and_says_so() {
    let mut repo = fake();
    let names: Vec<String> = (0..=MAX_ENTRIES).map(|n| format!("f{n:05}")).collect();
    let records: Vec<(&str, Record)> = names
        .iter()
        .map(|n| (n.as_str(), Record::file(b"x")))
        .collect();
    let id = snapshot(&mut repo, &records, "/");
    let list = restorer(repo, Path::new("/nonexistent"))
        .tree(&tree(&id, "/"))
        .unwrap();
    assert_eq!((list.rows.len(), list.truncated), (MAX_ENTRIES, true));
}

#[test]
fn what_is_not_there_is_missing_and_what_is_not_the_pinned_repository_is_refused() {
    let mut repo = fake();
    let id = snapshot(&mut repo, &[("a", Record::file(b"1"))], "/");
    let mut class = restorer(repo, Path::new("/nonexistent"));
    assert_eq!(
        class.tree(&tree(&id, "/nothing")).unwrap_err(),
        RestoreFailure::Missing
    );
    let other = TreeRequest {
        snapshot: "f".repeat(64),
        path: "/".to_owned(),
    };
    assert_eq!(class.tree(&other).unwrap_err(), RestoreFailure::Missing);
    let not_hex = TreeRequest {
        snapshot: "xyz".to_owned(),
        path: "/".to_owned(),
    };
    assert_eq!(class.tree(&not_hex).unwrap_err(), RestoreFailure::Refused);
    let up = tree(&id, "/a/../b");
    assert_eq!(
        class.tree(&up).unwrap_err(),
        RestoreFailure::Refused,
        "a path that cannot be one"
    );
    let mut wrong = RepoRestorer::new(
        fake(),
        RepoId::new(&"2".repeat(64)).unwrap(),
        Path::new("/nonexistent"),
        People {
            uids: 1..2,
            gids: 1..2,
            except: vec![],
        },
    );
    assert_eq!(wrong.snapshots().unwrap_err(), RestoreFailure::Refused);
    assert_eq!(
        wrong.tree(&tree(&id, "/")).unwrap_err(),
        RestoreFailure::Refused
    );
}

#[test]
fn exactly_as_many_snapshots_as_a_reply_may_hold_are_not_a_cut_list() {
    let mut repo = fake();
    for n in 0..MAX_SNAPSHOTS {
        snapshot(&mut repo, &[("a", Record::file(&n.to_le_bytes()))], "/home");
    }
    let list = restorer(repo, Path::new("/nonexistent"))
        .snapshots()
        .unwrap();
    assert_eq!((list.rows.len(), list.truncated), (MAX_SNAPSHOTS, false));
}
