//! The suite every [`Repository`] must pass, the fake and the real one alike, so that they
//! cannot drift. Test support: it panics on a failed case, like any test.

use crate::{
    EntryKind, Forgotten, Pattern, Planned, PruneSummary, Pruned, RepoError, RepoId, RepoPin,
    Repository, Retention, Settled, Skip, SnapshotId, SourceRoot, TreePath, info::CheckScope,
    limits::MAX_READ_BYTES, password::Password, retention::KeepPolicy, spec::BackupSpec,
};

/// A repository, a folder to back up, and the means to break the repository on purpose.
pub trait Harness {
    type Repo: Repository;

    fn repo(&mut self) -> &mut Self::Repo;
    fn root(&self) -> SourceRoot;
    /// Makes the content of the folder exactly these files (`relative path`, bytes).
    fn put(&mut self, files: &[(&str, &[u8])]);
    /// Removes the marker that says "this is the repository" (a folder in its place).
    fn lose_marker(&mut self);
}

/// Runs every case, each on a fresh harness.
pub fn run_all<H: Harness>(mut make: impl FnMut() -> H) {
    backup_list_and_read(&mut make());
    excludes_and_missing_root(&mut make());
    anchored_excludes(&mut make());
    forget_and_prune(&mut make());
    retention_guards(&mut make());
    forget_one_snapshot(&mut make());
    maintenance_with_nothing_to_do(&mut make());
    a_stale_plan_deletes_nothing(&mut make());
    check_and_keys(&mut make());
}

fn spec(root: &SourceRoot) -> BackupSpec {
    BackupSpec::new(root.clone())
}

fn backup_list_and_read<H: Harness>(h: &mut H) {
    let root = h.root();
    h.put(&[("a.txt", b"hello"), ("dir/b.txt", b"world")]);
    let info = h.repo().backup(&spec(&root)).unwrap();
    assert_eq!(h.repo().snapshots().unwrap(), std::slice::from_ref(&info));
    assert_eq!(info.paths, [root.as_str()]);

    let top = h.repo().list_dir(&info.id, &root.in_snapshot()).unwrap();
    let names: Vec<_> = top
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.kind, e.size))
        .collect();
    assert_eq!(
        names,
        [("a.txt", EntryKind::File, 5), ("dir", EntryKind::Folder, 0)]
    );
    assert!(top.entries[0].node.is_some() && !top.truncated && top.hidden_names == 0);

    let file = root.in_snapshot().join("a.txt").unwrap();
    assert_eq!(
        h.repo().read_file_at(&info.id, &file, 0, 5).unwrap(),
        b"hello"
    );
    assert_eq!(
        h.repo().read_file_at(&info.id, &file, 1, 3).unwrap(),
        b"ell"
    );
    assert_eq!(h.repo().read_file_at(&info.id, &file, 99, 3).unwrap(), b"");
    assert_eq!(h.repo().read_file_at(&info.id, &file, 0, 0).unwrap(), b"");
    let most = h.repo().read_file_at(&info.id, &file, 0, MAX_READ_BYTES);
    assert_eq!(most.unwrap(), b"hello");
    let over = h
        .repo()
        .read_file_at(&info.id, &file, 0, MAX_READ_BYTES + 1);
    assert_eq!(over, Err(RepoError::TooMany));

    let missing = root.in_snapshot().join("nope").unwrap();
    assert_eq!(
        h.repo().read_file_at(&info.id, &missing, 0, 1),
        Err(RepoError::NotFound)
    );
    assert_eq!(
        h.repo().list_dir(&info.id, &missing).map(|_| ()),
        Err(RepoError::NotFound)
    );
    let other = SnapshotId::new(&"1".repeat(64)).unwrap();
    assert_eq!(
        h.repo().list_dir(&other, &TreePath::root()).map(|_| ()),
        Err(RepoError::NotFound)
    );
}

fn excludes_and_missing_root<H: Harness>(h: &mut H) {
    let root = h.root();
    h.put(&[("keep.txt", b"k"), ("x.tmp", b"t"), ("cache/y", b"c")]);
    let wanted = spec(&root)
        .exclude(Pattern::new("*.tmp").unwrap())
        .unwrap()
        .exclude(Pattern::new("cache").unwrap())
        .unwrap();
    let info = h.repo().backup(&wanted).unwrap();
    let top = h.repo().list_dir(&info.id, &root.in_snapshot()).unwrap();
    let names: Vec<_> = top.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["keep.txt"]);

    let gone = SourceRoot::new("/nonexistent/sysdeck-backup-repo-test").unwrap();
    assert_eq!(h.repo().backup(&spec(&gone)), Err(RepoError::NotFound));
    assert_eq!(h.repo().snapshots().unwrap().len(), 1);
}

/// A pattern that starts with `/` is the root of the source and nothing below it: `/tmp` leaves out
/// the `tmp` of the root, not the `tmp` that a tree of data has inside. Without it, it is any name.
fn anchored_excludes<H: Harness>(h: &mut H) {
    let root = h.root();
    h.put(&[
        ("tmp/a", b"a"),
        ("data/tmp/b", b"b"),
        ("var/cache/c", b"c"),
        ("data/var/cache/d", b"d"),
        ("x.swp", b"x"),
        ("data/y.swp", b"y"),
    ]);
    let wanted = ["/tmp", "/var/cache", "*.swp"]
        .iter()
        .fold(spec(&root), |s, p| {
            s.exclude(Pattern::new(p).unwrap()).unwrap()
        });
    let info = h.repo().backup(&wanted).unwrap();
    let mut seen = Vec::new();
    let mut folders = vec![root.in_snapshot()];
    while let Some(dir) = folders.pop() {
        for entry in h.repo().list_dir(&info.id, &dir).unwrap().entries {
            let path = dir.join(&entry.name).unwrap();
            if entry.kind == EntryKind::Folder {
                folders.push(path);
            } else {
                seen.push(path.as_str().to_owned());
            }
        }
    }
    seen.sort();
    let prefix = root.in_snapshot();
    let relative: Vec<&str> = seen
        .iter()
        .map(|p| {
            p.strip_prefix(prefix.as_str())
                .unwrap_or(p)
                .trim_start_matches('/')
        })
        .collect();
    assert_eq!(relative, ["data/tmp/b", "data/var/cache/d"]);
}

fn three_snapshots<H: Harness>(h: &mut H) -> Vec<SnapshotId> {
    let root = h.root();
    for content in [b"one", b"two", b"six"] {
        h.put(&[("f.txt", content)]);
        h.repo().backup(&spec(&root)).unwrap();
    }
    h.repo()
        .snapshots()
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect()
}

fn forget_and_prune<H: Harness>(h: &mut H) {
    let before = three_snapshots(h);
    let policy = KeepPolicy::new(1, 0, 0, 0, 0).unwrap();
    let pin = h.repo().pin();
    let Planned::Ready(plan) = h.repo().plan_retention(&policy, &pin).unwrap() else {
        panic!("the guards should pass");
    };
    assert_eq!((plan.forget().len(), plan.keep()), (2, 1));
    assert!(plan.forget().iter().all(|id| before.contains(id)));
    let Retention::Applied { forgotten, .. } = h.repo().apply_retention(&plan).unwrap() else {
        panic!("nothing should skip");
    };
    assert_eq!(forgotten, plan.forget());
    let after = h.repo().snapshots().unwrap();
    assert_eq!(after.len(), 1);
    assert!(!forgotten.contains(&after[0].id));
    assert!(h.repo().check(CheckScope::Structure).unwrap().is_clean());
}

fn retention_guards<H: Harness>(h: &mut H) {
    three_snapshots(h);
    let policy = KeepPolicy::new(1, 0, 0, 0, 0).unwrap();
    let pin = h.repo().pin();
    let planned = |h: &mut H, pin: &RepoPin| h.repo().plan_retention(&policy, pin).unwrap();

    let other_repo = RepoPin {
        id: RepoId::new(&"2".repeat(64)).unwrap(),
        device: pin.device,
    };
    assert_eq!(
        planned(h, &other_repo),
        Planned::Skipped(Skip::WrongRepository)
    );
    let other_device = RepoPin {
        id: pin.id.clone(),
        device: pin.device.wrapping_add(1),
    };
    assert_eq!(
        planned(h, &other_device),
        Planned::Skipped(Skip::WrongDevice)
    );
    h.lose_marker();
    assert_eq!(planned(h, &pin), Planned::Skipped(Skip::MarkerMissing));
    assert_eq!(h.repo().snapshots().unwrap().len(), 3);
}

fn a_stale_plan_deletes_nothing<H: Harness>(h: &mut H) {
    three_snapshots(h);
    let policy = KeepPolicy::new(1, 0, 0, 0, 0).unwrap();
    let pin = h.repo().pin();
    let Planned::Ready(plan) = h.repo().plan_retention(&policy, &pin).unwrap() else {
        panic!("the guards should pass");
    };
    let root = h.root();
    h.put(&[("f.txt", b"later")]);
    h.repo().backup(&spec(&root)).unwrap();
    let applied = h.repo().apply_retention(&plan).unwrap();
    assert_eq!(applied, Retention::Skipped(Skip::PlanChanged));
    assert_eq!(h.repo().snapshots().unwrap().len(), 4);
}

fn check_and_keys<H: Harness>(h: &mut H) {
    three_snapshots(h);
    assert!(h.repo().check(CheckScope::Structure).unwrap().is_clean());
    assert!(
        h.repo()
            .check(CheckScope::read_data(100).unwrap())
            .unwrap()
            .is_clean()
    );
    h.repo()
        .add_key(&Password::new("a recovery password".into()).unwrap())
        .unwrap();
}

fn forget_one_snapshot<H: Harness>(h: &mut H) {
    let ids = three_snapshots(h);
    let pin = h.repo().pin();
    let other_repo = RepoPin {
        id: RepoId::new(&"2".repeat(64)).unwrap(),
        device: pin.device,
    };
    assert_eq!(
        h.repo().forget(&ids[1], &other_repo),
        Ok(Forgotten::Skipped(Skip::WrongRepository))
    );
    assert_eq!(h.repo().snapshots().unwrap().len(), 3);

    let absent = SnapshotId::new(&"1".repeat(64)).unwrap();
    assert_eq!(h.repo().forget(&absent, &pin), Err(RepoError::NotFound));

    assert_eq!(h.repo().forget(&ids[1], &pin), Ok(Forgotten::Done));
    let left: Vec<_> = h
        .repo()
        .snapshots()
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(left, [ids[0].clone(), ids[2].clone()]);

    h.lose_marker();
    assert_eq!(
        h.repo().forget(&ids[0], &pin),
        Ok(Forgotten::Skipped(Skip::MarkerMissing))
    );
    assert_eq!(h.repo().snapshots().unwrap().len(), 2);
}

fn maintenance_with_nothing_to_do<H: Harness>(h: &mut H) {
    three_snapshots(h);
    let pin = h.repo().pin();
    assert_eq!(h.repo().incomplete().unwrap(), []);
    assert_eq!(
        h.repo().settle_incomplete(&pin).unwrap(),
        Settled::default()
    );
    assert_eq!(
        h.repo().prune(&pin).unwrap(),
        Pruned::Done(PruneSummary::default())
    );
    let other_repo = RepoPin {
        id: RepoId::new(&"2".repeat(64)).unwrap(),
        device: pin.device,
    };
    assert_eq!(
        h.repo().prune(&other_repo).unwrap(),
        Pruned::Skipped(Skip::WrongRepository)
    );
    h.lose_marker();
    assert_eq!(
        h.repo().prune(&pin).unwrap(),
        Pruned::Skipped(Skip::MarkerMissing)
    );
    assert_eq!(
        h.repo().snapshots().unwrap().len(),
        3,
        "nothing was forgotten"
    );
}
