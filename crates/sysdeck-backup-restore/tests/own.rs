//! What a class that hands a restore to a person does with folders besides the writer: make one with
//! a mode, move one without replacing anything, say that one is in use, and give a tree away.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

use sysdeck_backup_restore::{Dir, RestoreError, hand_over};
use sysdeck_testutil::TempDir;

/// A group of this user other than the primary one: the only other owner that anybody may give a file to.
fn another_group(own: u32) -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find_map(|l| l.strip_prefix("Groups:"))?;
    line.split_whitespace()
        .filter_map(|g| g.parse().ok())
        .find(|g| *g != own)
}

#[test]
fn a_folder_is_made_with_the_mode_that_is_asked_and_is_never_made_over_another() {
    let dir = TempDir::new("own-mode");
    let d = Dir::open(dir.path()).unwrap();
    d.make_dir_with("open", 0o711).unwrap();
    d.make_dir_with("shut", 0o700).unwrap();
    let mode = |n: &str| {
        fs::metadata(dir.path().join(n))
            .unwrap()
            .permissions()
            .mode()
            & 0o7777
    };
    assert_eq!((mode("open"), mode("shut")), (0o711, 0o700));
    assert_eq!(
        d.make_dir_with("open", 0o700).err(),
        Some(RestoreError::Duplicate)
    );
    assert_eq!(mode("open"), 0o711, "and what was there is as it was");
    assert!(d.make_dir_with("a/b", 0o700).is_err() && d.make_dir_with("..", 0o700).is_err());
}

#[test]
fn a_folder_moves_to_another_without_replacing_anything() {
    let dir = TempDir::new("own-move");
    let (from, to) = (dir.path().join("from"), dir.path().join("to"));
    fs::create_dir_all(from.join("run/inner")).unwrap();
    fs::write(from.join("run/inner/f"), b"kept").unwrap();
    fs::create_dir_all(to.join("taken")).unwrap();
    fs::write(to.join("taken/mine"), b"mine").unwrap();
    let (a, b) = (Dir::open(&from).unwrap(), Dir::open(&to).unwrap());
    a.rename_into("run", &b, "new").unwrap();
    assert_eq!(fs::read(to.join("new/inner/f")).unwrap(), b"kept");
    assert!(!from.join("run").exists());
    fs::create_dir(from.join("again")).unwrap();
    assert_eq!(
        a.rename_into("again", &b, "taken").err(),
        Some(RestoreError::Duplicate)
    );
    assert_eq!(
        fs::read(to.join("taken/mine")).unwrap(),
        b"mine",
        "what was taken is still there"
    );
    assert!(
        from.join("again").exists(),
        "and what was moved is still where it was"
    );
    assert!(a.rename_into("again", &b, "a/b").is_err() && a.rename_into("..", &b, "x").is_err());
}

#[test]
fn a_folder_is_in_use_for_as_long_as_somebody_holds_it_and_nobody_waits() {
    let dir = TempDir::new("own-lock");
    let (one, two) = (
        Dir::open(dir.path()).unwrap(),
        Dir::open(dir.path()).unwrap(),
    );
    one.hold_shared().unwrap();
    two.hold_shared().unwrap();
    assert_eq!(two.take_alone(), Ok(false), "in use by the other, shared");
    one.let_go().unwrap();
    assert_eq!(
        two.take_alone(),
        Ok(true),
        "the other let go: it is its own"
    );
    assert_eq!(
        one.take_alone(),
        Ok(false),
        "and now it is the other that cannot"
    );
    drop(two);
    assert_eq!(
        one.take_alone(),
        Ok(true),
        "a holder that ends lets go, whatever way it ends"
    );
}

#[test]
fn a_tree_is_given_from_the_leaves_up_a_link_is_not_followed_and_the_folder_itself_is_not_given() {
    let me = fs::metadata("/proc/self").unwrap();
    let (uid, own) = (me.uid(), me.gid());
    let Some(other) = another_group(own) else {
        return; // this user has no other group: there is nothing to see being given
    };
    let dir = TempDir::new("own-give");
    let tree = dir.path().join("tree");
    fs::create_dir_all(tree.join("a/b")).unwrap();
    fs::write(tree.join("a/b/f"), b"x").unwrap();
    fs::write(tree.join("top"), b"y").unwrap();
    let outside = dir.path().join("outside");
    fs::write(&outside, b"not part of it").unwrap();
    symlink(&outside, tree.join("a/link")).unwrap();
    hand_over(&Dir::open(&tree).unwrap(), uid, other).unwrap();
    for path in ["a", "a/b", "a/b/f", "top"] {
        assert_eq!(
            fs::metadata(tree.join(path)).unwrap().gid(),
            other,
            "{path}"
        );
    }
    assert_eq!(
        fs::symlink_metadata(tree.join("a/link")).unwrap().gid(),
        other,
        "the link is given"
    );
    assert_eq!(
        fs::metadata(&outside).unwrap().gid(),
        own,
        "what it points to is not"
    );
    assert_eq!(
        fs::metadata(&tree).unwrap().gid(),
        own,
        "the folder itself is for the caller to give last"
    );
}

#[test]
fn a_tree_that_is_given_to_nobody_new_is_still_walked_and_one_too_deep_is_not() {
    let me = fs::metadata("/proc/self").unwrap();
    let dir = TempDir::new("own-deep");
    let mut path = dir.path().join("t");
    for _ in 0..257 {
        path.push("d");
    }
    fs::create_dir_all(&path).unwrap();
    let top = Dir::open(&dir.path().join("t")).unwrap();
    assert_eq!(
        hand_over(&top, me.uid(), me.gid()),
        Err(RestoreError::TooDeep)
    );
}

#[test]
fn the_deepest_tree_that_a_restore_can_make_is_given_and_one_level_more_is_not() {
    let me = fs::metadata("/proc/self").unwrap();
    let dir = TempDir::new("own-edge");
    let mut path = dir.path().join("t");
    for _ in 0..256 {
        path.push("d");
    }
    fs::create_dir_all(&path).unwrap();
    let top = Dir::open(&dir.path().join("t")).unwrap();
    assert_eq!(
        hand_over(&top, me.uid(), me.gid()),
        Ok(()),
        "256 levels below the folder"
    );
    fs::create_dir(path.join("d")).unwrap();
    assert_eq!(
        hand_over(&top, me.uid(), me.gid()),
        Err(RestoreError::TooDeep),
        "257"
    );
}

#[test]
fn the_mode_that_is_asked_for_is_the_mode_whatever_the_umask_of_the_process() {
    let dir = TempDir::new("own-umask");
    let d = Dir::open(dir.path()).unwrap();
    let before = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    let made = d.make_dir_with("open", 0o711).map(drop);
    rustix::process::umask(before);
    made.unwrap();
    let mode = fs::metadata(dir.path().join("open"))
        .unwrap()
        .permissions()
        .mode()
        & 0o7777;
    assert_eq!(
        mode, 0o711,
        "a unit that runs with `UMask=0077` still makes the folder of a person enterable"
    );
}
