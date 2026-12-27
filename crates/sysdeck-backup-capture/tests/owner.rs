//! Giving a tree away: what is given is what is in the folders that were opened, never what a
//! link points to. The owner can only be seen to change without being root through a group.

use std::{fs, os::unix::fs::symlink, process::Command};

use sysdeck_backup_capture::{Owner, give, owner_of};
use sysdeck_testutil::TempDir;

/// The owner of the folder and, if this user has one, a second group to give to.
fn owners(dir: &TempDir) -> Option<(Owner, Owner)> {
    let mine = owner_of(dir.path()).unwrap();
    let out = Command::new("id").arg("-G").output().ok()?;
    let gid = String::from_utf8(out.stdout)
        .ok()?
        .split_whitespace()
        .filter_map(|g| g.parse::<u32>().ok())
        .find(|g| *g != mine.gid)?;
    Some((mine, Owner { gid, ..mine }))
}

#[test]
fn a_tree_is_given_whole_and_what_its_links_point_to_is_not() {
    let dir = TempDir::new("capture-owner-links");
    let Some((mine, other)) = owners(&dir) else {
        return;
    };
    let root = dir.path().join("root");
    let outside = dir.path().join("outside");
    fs::create_dir_all(root.join("keys")).unwrap();
    fs::write(root.join("keys/a"), b"").unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("kept"), b"").unwrap();
    symlink(&outside, root.join("to-folder")).unwrap();
    symlink(outside.join("kept"), root.join("keys/to-file")).unwrap();
    give(&root, other).unwrap();
    for given in ["", "keys", "keys/a", "to-folder", "keys/to-file"] {
        assert_eq!(owner_of(&root.join(given)).unwrap(), other, "{given:?}");
    }
    for kept in [outside.clone(), outside.join("kept")] {
        assert_eq!(owner_of(&kept).unwrap(), mine, "{kept:?}");
    }
}

#[test]
fn a_link_in_the_place_of_the_folder_is_refused_and_nothing_is_given() {
    let dir = TempDir::new("capture-owner-swapped");
    let Some((mine, other)) = owners(&dir) else {
        return;
    };
    let real = dir.path().join("real");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("file"), b"").unwrap();
    let link = dir.path().join("repo");
    symlink(&real, &link).unwrap();
    assert!(give(&link, other).is_err());
    for kept in [link, real.clone(), real.join("file")] {
        assert_eq!(owner_of(&kept).unwrap(), mine, "{kept:?}");
    }
}

#[test]
fn a_path_with_no_name_is_refused() {
    let dir = TempDir::new("capture-owner-noname");
    let mine = owner_of(dir.path()).unwrap();
    assert!(give(std::path::Path::new("/"), mine).is_err());
    assert!(give(&dir.path().join("gone"), mine).is_err());
}
