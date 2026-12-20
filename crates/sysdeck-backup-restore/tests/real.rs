//! A restore from a repository made by the real library, of a tree that has a little of everything:
//! what is written back is read from the disk and compared.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;

use sysdeck_backup_repo::{
    BackupSpec, Password, RepoPath, Repository, RusticRepository, SourceRoot, TreePath,
};
use sysdeck_backup_restore::{Dir, Limits, Request, restore};
use sysdeck_testutil::TempDir;

#[test]
fn a_real_tree_comes_back_as_it_was_without_what_must_not_come_back() {
    let dir = TempDir::new("restore-real");
    let src = dir.path().join("src");
    fs::create_dir_all(src.join("top/sub")).unwrap();
    let big: Vec<u8> = (0..(3 << 20)).map(|n| (n % 253) as u8).collect();
    fs::write(src.join("top/big"), &big).unwrap();
    fs::write(src.join("top/small"), b"hello").unwrap();
    fs::write(src.join("top/sub/suid"), b"x").unwrap();
    fs::set_permissions(src.join("top/sub/suid"), fs::Permissions::from_mode(0o4755)).unwrap();
    fs::set_permissions(src.join("top/sub"), fs::Permissions::from_mode(0o2750)).unwrap();
    symlink("small", src.join("top/ok")).unwrap();
    symlink("/etc/shadow", src.join("top/abs")).unwrap();
    symlink("../../../../escape", src.join("top/sub/up")).unwrap();
    symlink(std::ffi::OsStr::from_bytes(b"caf\xe9"), src.join("top/odd")).unwrap();
    fs::hard_link(src.join("top/small"), src.join("top/again")).unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(src.join("top/fifo"))
            .status()
            .unwrap()
            .success()
    );

    let folder = RepoPath::new(dir.path().join("repo").to_str().unwrap()).unwrap();
    let mut repo =
        RusticRepository::init(&folder, &Password::new("a test password".into()).unwrap()).unwrap();
    let root = SourceRoot::new(src.to_str().unwrap()).unwrap();
    let id = repo.backup(&BackupSpec::new(root.clone())).unwrap().id;

    let top = root.in_snapshot().join("top").unwrap();
    let expect = repo.node(&id, &top).unwrap().id.unwrap();
    let out = dir.path().join("out");
    fs::create_dir(&out).unwrap();
    let request = Request {
        snapshot: id,
        path: top,
        expect,
        run: 1,
        limits: Limits::default(),
    };
    let report = restore(&repo, &request, &Dir::open(&out).unwrap(), &mut ()).unwrap();

    let back = out.join("top");
    assert_eq!(fs::read(back.join("big")).unwrap(), big);
    assert_eq!(fs::read(back.join("small")).unwrap(), b"hello");
    assert_eq!(
        fs::read(back.join("again")).unwrap(),
        b"hello",
        "a hard link comes back as a file of its own"
    );
    assert_eq!(
        fs::read_link(back.join("ok")).unwrap().to_str(),
        Some("small")
    );
    for gone in ["abs", "odd", "fifo", "sub/up"] {
        assert!(
            fs::symlink_metadata(back.join(gone)).is_err(),
            "{gone} must not come back"
        );
    }
    let mode = |p: &str| {
        fs::symlink_metadata(back.join(p))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777
    };
    assert_eq!(
        (mode("sub/suid"), mode("sub")),
        (0o755, 0o750),
        "no setuid and no setgid"
    );
    assert_eq!(
        (
            report.files,
            report.folders,
            report.links,
            report.links_skipped,
            report.specials_skipped
        ),
        (4, 2, 1, 3, 1)
    );
    assert_eq!(
        (report.special_bits_cleared, report.bytes),
        (2, big.len() as u64 + 5 + 5 + 1)
    );
    assert!(repo.node(&request.snapshot, &TreePath::root()).is_ok());
}
