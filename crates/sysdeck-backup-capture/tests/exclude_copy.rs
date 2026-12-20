//! A copy that leaves out what the list says, on a real repository: what is in the snapshot is
//! read back, and what is not there is not.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};

use sysdeck_backup_capture::{RepoCopier, parse_exclusions};
use sysdeck_backup_repo::{
    EntryKind, Password, RepoPath, Repository, RusticRepository, SnapshotId, SourceRoot, TreePath,
};
use sysdeck_backup_snap::{LvmName, RunId, Source, VolumeList};
use sysdeck_backup_wire::{CaptureRequest, Copier};
use sysdeck_testutil::TempDir;

fn mounted(_: &Path) -> bool {
    true
}

fn every_file(
    repo: &RusticRepository,
    snapshot: &SnapshotId,
    dir: &TreePath,
    out: &mut Vec<String>,
) {
    for entry in repo.list_dir(snapshot, dir).unwrap().entries {
        let path = dir.join(&entry.name).unwrap();
        match entry.kind {
            EntryKind::Folder => every_file(repo, snapshot, &path, out),
            _ => out.push(path.as_str().to_owned()),
        }
    }
}

/// A volume mounted as a run does it, with a tree that has a little of everything that is left out
/// and a little of what only looks like it.
fn world(dir: &TempDir) -> (RusticRepository, PathBuf) {
    let mounts = dir.path().join("mnt");
    let root = mounts.join(RunId::new(0xab).to_string());
    for file in [
        "nix/store/a",
        "var/cache/b",
        "tmp/c",
        "var/tmp/d",
        "data/tmp/kept",
        "data/var/cache/kept",
        "var/lib/kept",
        "notes.swp",
        "downloads/x",
        "other/downloads/y",
    ] {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, file).unwrap();
    }
    let folder = RepoPath::new(dir.path().join("repo").to_str().unwrap()).unwrap();
    let repo = RusticRepository::init(
        &folder,
        &Password::new("a key for the tests".into()).unwrap(),
    )
    .unwrap();
    (repo, mounts)
}

fn files_of(list: &str, lv: &str) -> Vec<String> {
    let dir = TempDir::new("exclude-copy");
    let (repo, mounts) = world(&dir);
    let volumes = VolumeList::parse("vg0/home /home\nvg0/data /data\n").unwrap();
    let pinned = repo.pin().id;
    let mut copier = RepoCopier::new(repo, pinned, volumes, mounts, mounted)
        .with_exclusions(parse_exclusions(list).unwrap());
    let receipt = copier
        .copy(&CaptureRequest {
            run: RunId::new(0xab),
            source: Source::lvm(&LvmName::new("vg0").unwrap(), &LvmName::new(lv).unwrap()),
        })
        .unwrap();
    let id = SnapshotId::new(receipt.as_str()).unwrap();
    let recorded = SourceRoot::new(if lv == "home" { "/home" } else { "/data" }).unwrap();
    let mut files = Vec::new();
    every_file(
        copier.repository(),
        &id,
        &recorded.in_snapshot(),
        &mut files,
    );
    files.sort();
    files
}

#[test]
fn the_fixed_list_is_left_out_at_the_root_of_the_volume_and_nowhere_else() {
    let files = files_of("", "home");
    assert_eq!(
        files,
        [
            "home/data/tmp/kept",
            "home/data/var/cache/kept",
            "home/downloads/x",
            "home/notes.swp",
            "home/other/downloads/y",
            "home/var/lib/kept",
        ],
        "nix/store, var/cache, tmp and var/tmp of the root are gone and the ones inside data are not"
    );
}

#[test]
fn what_the_list_adds_is_for_the_volumes_it_names() {
    let list = "*: *.swp\nvg0/home: /downloads\n";
    let home = files_of(list, "home");
    assert!(!home.contains(&"home/notes.swp".to_owned()), "{home:?}");
    assert!(!home.contains(&"home/downloads/x".to_owned()), "{home:?}");
    assert!(
        home.contains(&"home/other/downloads/y".to_owned()),
        "an anchored pattern is for the root only: {home:?}"
    );
    let data = files_of(list, "data");
    assert!(
        !data.contains(&"data/notes.swp".to_owned()),
        "for every volume: {data:?}"
    );
    assert!(
        data.contains(&"data/downloads/x".to_owned()),
        "the other volume keeps what only the first leaves out: {data:?}"
    );
}
