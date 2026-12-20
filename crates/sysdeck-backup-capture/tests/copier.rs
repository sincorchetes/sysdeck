#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use sysdeck_backup_capture::{RepoCopier, is_mount_point};
use sysdeck_backup_repo::{FakeRepository, Password, RepoId, Repository, SourceRoot};
use sysdeck_backup_snap::{CopyFailure, LvmName, RunId, Source, VolumeList};
use sysdeck_backup_wire::{CaptureRequest, Copier, Reach};
use sysdeck_testutil::TempDir;

const MOUNTS: &str = "/run/sysdeck-backup-mnt";

fn request(lv: &str) -> CaptureRequest {
    CaptureRequest {
        run: RunId::new(0xab),
        source: Source::lvm(&LvmName::new("vg0").unwrap(), &LvmName::new(lv).unwrap()),
    }
}

fn mounted(_: &Path) -> bool {
    true
}

fn not_mounted(_: &Path) -> bool {
    false
}

fn copier(mounted: fn(&Path) -> bool) -> RepoCopier<FakeRepository> {
    let mut repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let at = SourceRoot::new(&format!("{MOUNTS}/00000000000000ab")).unwrap();
    repo.seed(&at, &[("a.txt", b"hello")]);
    let volumes = VolumeList::parse("vg0/home /home\nvg0/bare\n").unwrap();
    let pinned = repo.pin().id;
    RepoCopier::new(repo, pinned, volumes, PathBuf::from(MOUNTS), mounted)
}

#[test]
fn the_snapshot_of_the_run_is_copied_under_the_path_the_list_of_root_gives() {
    let mut copier = copier(mounted);
    let receipt = copier.copy(&request("home")).unwrap();
    let snapshots = copier.repository().snapshots().unwrap();
    assert_eq!(snapshots.len(), 1);
    assert_eq!(snapshots[0].id.as_str(), receipt.as_str());
    assert_eq!(snapshots[0].paths, ["/home"]);
}

#[test]
fn what_is_not_on_the_list_or_has_no_path_or_is_not_mounted_is_refused_and_copies_nothing() {
    for (lv, mount) in [
        ("other", mounted as fn(&Path) -> bool),
        ("bare", mounted),
        ("home", not_mounted),
    ] {
        let mut copier = copier(mount);
        assert_eq!(copier.copy(&request(lv)), Err(CopyFailure::Refused), "{lv}");
        assert!(copier.repository().snapshots().unwrap().is_empty());
    }
}

#[test]
fn a_run_whose_snapshot_is_not_there_is_refused() {
    let mut copier = copier(mounted);
    let other = CaptureRequest {
        run: RunId::new(0xcd),
        ..request("home")
    };
    assert_eq!(copier.copy(&other), Err(CopyFailure::Refused));
}

#[test]
fn only_a_folder_on_another_device_than_its_parent_is_a_mount_point() {
    assert!(is_mount_point(Path::new("/proc")));
    assert!(!is_mount_point(Path::new("/")), "the root has no parent");
    let dir = TempDir::new("capture-mount");
    let inside = dir.path().join("inside");
    std::fs::create_dir(&inside).unwrap();
    std::fs::write(dir.path().join("file"), b"x").unwrap();
    assert!(!is_mount_point(&inside));
    assert!(!is_mount_point(&dir.path().join("file")));
    assert!(!is_mount_point(&dir.path().join("absent")));
    assert!(!is_mount_point(&dir.path().join("absent/deeper")));
}

#[test]
fn a_repository_that_is_not_the_pinned_one_is_never_written_to() {
    let mut repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let at = SourceRoot::new(&format!("{MOUNTS}/00000000000000ab")).unwrap();
    repo.seed(&at, &[("a.txt", b"hello")]);
    let volumes = VolumeList::parse("vg0/home /home\n").unwrap();
    let other = RepoId::new(&"2".repeat(64)).unwrap();
    let mut copier = RepoCopier::new(repo, other, volumes, PathBuf::from(MOUNTS), mounted);
    assert_eq!(copier.copy(&request("home")), Err(CopyFailure::Refused));
    assert!(copier.repository().snapshots().unwrap().is_empty());
}

#[test]
fn the_probe_tells_the_pinned_repository_from_another_one() {
    assert_eq!(copier(mounted).probe(), Ok(Reach::Reachable));
    let repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let other = RepoId::new(&"2".repeat(64)).unwrap();
    let volumes = VolumeList::parse("vg0/home /home\n").unwrap();
    let mut wrong = RepoCopier::new(repo, other, volumes, PathBuf::from(MOUNTS), mounted);
    assert_eq!(wrong.probe(), Ok(Reach::Wrong));
}

#[test]
fn a_dataset_is_copied_under_its_own_path_and_one_that_is_not_listed_is_not() {
    let mut repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let at = SourceRoot::new(&format!("{MOUNTS}/00000000000000ab")).unwrap();
    repo.seed(&at, &[("a.txt", b"hello")]);
    let volumes =
        VolumeList::parse_sources("vg0/home /home\nzfs:tank/data /srv/data\nzfs:tank/bare\n")
            .unwrap();
    let pinned = repo.pin().id;
    let mut copier = RepoCopier::new(repo, pinned, volumes, PathBuf::from(MOUNTS), mounted);
    let ask = |dataset: &str| CaptureRequest {
        run: RunId::new(0xab),
        source: Source::parse(&format!("zfs:{dataset}")).unwrap(),
    };
    for refused in ["tank/other", "tank/bare", "vg0/home"] {
        assert_eq!(
            copier.copy(&ask(refused)),
            Err(CopyFailure::Refused),
            "{refused}"
        );
    }
    assert!(copier.repository().snapshots().unwrap().is_empty());
    copier.copy(&ask("tank/data")).unwrap();
    assert_eq!(
        copier.repository().snapshots().unwrap()[0].paths,
        ["/srv/data"]
    );
}

#[test]
fn a_subvolume_is_copied_under_its_own_path_and_only_the_one_that_is_listed() {
    let fs = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
    let mut repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let at = SourceRoot::new(&format!("{MOUNTS}/00000000000000ab")).unwrap();
    repo.seed(&at, &[("a.txt", b"hello")]);
    let volumes =
        VolumeList::parse_all(&format!("btrfs:{fs}/@home /home\nbtrfs:{fs}/@bare\n")).unwrap();
    let pinned = repo.pin().id;
    let mut copier = RepoCopier::new(repo, pinned, volumes, PathBuf::from(MOUNTS), mounted);
    let ask = |subvolume: &str| CaptureRequest {
        run: RunId::new(0xab),
        source: Source::parse(&format!("btrfs:{fs}/{subvolume}")).unwrap(),
    };
    for refused in ["@other", "@bare"] {
        assert_eq!(
            copier.copy(&ask(refused)),
            Err(CopyFailure::Refused),
            "{refused}"
        );
    }
    assert!(copier.repository().snapshots().unwrap().is_empty());
    copier.copy(&ask("@home")).unwrap();
    assert_eq!(copier.repository().snapshots().unwrap()[0].paths, ["/home"]);
}
