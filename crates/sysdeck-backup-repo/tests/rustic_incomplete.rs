//! The snapshots of backups that lost something and could not be forgotten when they ended: they
//! are noted in the repository, and maintenance settles them under the guards of `forget`.

mod common;

use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use common::{Real, password, repo_path};
use sysdeck_backup_repo::{
    BackupSpec, RepoError, Repository, RusticRepository, Settled, SnapshotId, contract::Harness,
};

fn list(dir: &Path) -> Vec<String> {
    fs::read_to_string(dir.join("sysdeck-incomplete"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// A repository where the unreadable file makes a backup incomplete and the marker is gone, so
/// that the snapshot cannot be forgotten at once: it is noted, and the test sees the list.
fn with_a_snapshot_that_could_not_be_forgotten() -> Option<(Real, SnapshotId)> {
    let mut real = Real::new();
    real.put(&[("a", b"readable"), ("secret", b"not for this user")]);
    let secret = real.source_dir().join("secret");
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
    fs::File::open(&secret).err()?;
    let marker = real.repo_dir().join("sysdeck-marker");
    let text = fs::read(&marker).unwrap();
    fs::remove_file(&marker).unwrap();
    let result = real.repo.backup(&BackupSpec::new(real.root()));
    assert_eq!(result, Err(RepoError::Incomplete { forgotten: false }));
    fs::write(&marker, text).unwrap();
    let id = real.repo.unforgotten_snapshot().cloned().unwrap();
    Some((real, id))
}

#[test]
fn a_snapshot_that_could_not_be_forgotten_is_noted_in_the_repository_and_settled_later() {
    let Some((mut real, id)) = with_a_snapshot_that_could_not_be_forgotten() else {
        return;
    };
    assert_eq!(list(&real.repo_dir()), [id.as_str()], "noted, one line");
    assert_eq!(real.repo.incomplete().unwrap(), std::slice::from_ref(&id));
    let mode = fs::metadata(real.repo_dir().join("sysdeck-incomplete")).unwrap();
    assert_eq!(mode.permissions().mode() & 0o777, 0o600);
    assert!(
        !real.repo_dir().join("sysdeck-incomplete.tmp").exists(),
        "no temporary is left"
    );
    // Another process opens the repository: the list is what tells it.
    let other = RusticRepository::open(&repo_path(real.dir.path()), &password()).unwrap();
    assert_eq!(other.incomplete().unwrap(), std::slice::from_ref(&id));

    let pin = real.repo.pin();
    let settled = real.repo.settle_incomplete(&pin).unwrap();
    assert_eq!(
        settled,
        Settled {
            forgotten: vec![id],
            ..Settled::default()
        }
    );
    assert!(real.repo.snapshots().unwrap().is_empty());
    assert!(real.repo.incomplete().unwrap().is_empty());
    assert!(
        !real.repo_dir().join("sysdeck-incomplete").exists(),
        "an empty list is no file"
    );
}

#[test]
fn an_entry_stays_while_its_snapshot_cannot_be_forgotten_and_goes_when_it_is_not_there() {
    let Some((mut real, id)) = with_a_snapshot_that_could_not_be_forgotten() else {
        return;
    };
    let pin = real.repo.pin();
    let held = fs::File::options()
        .create(true)
        .append(true)
        .open(real.repo_dir().join("sysdeck-lock"))
        .unwrap();
    held.lock_shared().unwrap();
    let busy = real.repo.settle_incomplete(&pin).unwrap();
    assert_eq!(
        busy,
        Settled {
            kept: vec![id.clone()],
            ..Settled::default()
        }
    );
    drop(held);

    let wrong = sysdeck_backup_repo::RepoPin {
        id: sysdeck_backup_repo::RepoId::new(&"2".repeat(64)).unwrap(),
        device: pin.device,
    };
    let guarded = real.repo.settle_incomplete(&wrong).unwrap();
    assert_eq!(guarded.kept, std::slice::from_ref(&id));
    assert_eq!(
        real.repo.snapshots().unwrap().len(),
        1,
        "nothing was forgotten"
    );
    assert_eq!(
        list(&real.repo_dir()),
        [id.as_str()],
        "the entry is still there"
    );

    // Somebody else forgets it: the entry is no longer about anything.
    real.repo.forget(&id, &pin).unwrap();
    let gone = real.repo.settle_incomplete(&pin).unwrap();
    assert_eq!(
        gone,
        Settled {
            gone: vec![id],
            ..Settled::default()
        }
    );
    assert!(real.repo.incomplete().unwrap().is_empty());
}

#[test]
fn the_list_is_bounded_once_and_a_line_that_is_not_an_id_stops_maintenance() {
    let mut real = Real::new();
    let list_file = real.repo_dir().join("sysdeck-incomplete");
    assert!(
        real.repo.incomplete().unwrap().is_empty(),
        "no file, no entries"
    );
    for bad in [
        "not an id\n",
        &format!("{}\n", "a".repeat(63)),
        &format!("{}\n\n", "a".repeat(64)),
        "\u{0}\n",
    ] {
        fs::write(&list_file, bad).unwrap();
        assert_eq!(real.repo.incomplete(), Err(RepoError::Corrupt), "{bad:?}");
    }
    let pin = real.repo.pin();
    assert_eq!(real.repo.settle_incomplete(&pin), Err(RepoError::Corrupt));
    let many: String = (0..1_001).map(|n| format!("{n:064x}\n")).collect();
    fs::write(&list_file, &many).unwrap();
    assert_eq!(
        real.repo.incomplete(),
        Err(RepoError::Corrupt),
        "more than the bound"
    );
    let full: String = (0..1_000).map(|n| format!("{n:064x}\n")).collect();
    fs::write(&list_file, &full).unwrap();
    assert_eq!(real.repo.incomplete().unwrap().len(), 1_000);
    fs::remove_file(&list_file).unwrap();
    assert!(real.repo.incomplete().unwrap().is_empty());
}
