//! The fake passes the same suite as the real repository, and keeps its own promises.

use sysdeck_backup_repo::{
    FakeRepository, Password, RepoError, Repository, SourceRoot, TreePath,
    contract::{Harness, run_all},
};

struct FakeHarness(FakeRepository);

impl FakeHarness {
    fn new() -> Self {
        Self(FakeRepository::init(&Password::new("pw".into()).unwrap()))
    }
}

impl Harness for FakeHarness {
    type Repo = FakeRepository;

    fn repo(&mut self) -> &mut FakeRepository {
        &mut self.0
    }

    fn root(&self) -> SourceRoot {
        SourceRoot::new("/work/data").unwrap()
    }

    fn put(&mut self, files: &[(&str, &[u8])]) {
        let root = self.root();
        self.0.seed(&root, files);
    }

    fn lose_marker(&mut self) {
        self.0.lose_marker();
    }
}

#[test]
fn the_fake_passes_the_contract() {
    run_all(FakeHarness::new);
}

#[test]
fn a_wrong_password_does_not_open_and_an_added_key_does() {
    let mut repo = FakeRepository::init(&Password::new("first".into()).unwrap());
    let second = Password::new("second".into()).unwrap();
    assert!(matches!(repo.open(&second), Err(RepoError::WrongPassword)));
    repo.add_key(&second).unwrap();
    assert!(repo.open(&second).is_ok());
}

#[test]
fn a_hostile_name_is_counted_and_left_out_of_the_listing() {
    let mut h = FakeHarness::new();
    h.put(&[("good", b"x"), ("bad\nname", b"y")]);
    let root = h.root();
    let info = h
        .repo()
        .backup(&sysdeck_backup_repo::BackupSpec::new(root.clone()))
        .unwrap();
    let listing = h.repo().list_dir(&info.id, &root.in_snapshot()).unwrap();
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.hidden_names, 1);
    assert!(h.repo().list_dir(&info.id, &TreePath::root()).is_ok());
}

#[test]
fn many_entries_are_cut_and_flagged() {
    let mut h = FakeHarness::new();
    let names: Vec<String> = (0..5_001).map(|n| format!("f{n:05}")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    h.put(&files);
    let root = h.root();
    let info = h
        .repo()
        .backup(&sysdeck_backup_repo::BackupSpec::new(root.clone()))
        .unwrap();
    let listing = h.repo().list_dir(&info.id, &root.in_snapshot()).unwrap();
    assert_eq!(listing.entries.len(), 5_000);
    assert!(listing.truncated);
}

#[test]
fn a_lock_or_a_damage_makes_retention_skip() {
    use sysdeck_backup_repo::{CheckScope, KeepPolicy, Planned, Skip};
    let policy = KeepPolicy::new(1, 0, 0, 0, 0).unwrap();
    let mut locked = FakeHarness::new();
    let pin = locked.repo().pin();
    locked.0.hold_lock();
    let planned = locked.repo().plan_retention(&policy, &pin).unwrap();
    assert_eq!(planned, Planned::Skipped(Skip::Locked));

    let mut damaged = FakeHarness::new();
    damaged.0.damage();
    let planned = damaged.repo().plan_retention(&policy, &pin).unwrap();
    assert_eq!(planned, Planned::Skipped(Skip::CheckFailed));
    let report = damaged.repo().check(CheckScope::Structure).unwrap();
    assert_eq!(report.errors, 1);
}

#[test]
fn a_moved_device_is_not_the_pinned_one() {
    use sysdeck_backup_repo::{KeepPolicy, Planned, Skip};
    let mut h = FakeHarness::new();
    let pin = h.repo().pin();
    h.0.move_device(pin.device + 1);
    let policy = KeepPolicy::new(1, 0, 0, 0, 0).unwrap();
    let planned = h.repo().plan_retention(&policy, &pin).unwrap();
    assert_eq!(planned, Planned::Skipped(Skip::WrongDevice));
}
