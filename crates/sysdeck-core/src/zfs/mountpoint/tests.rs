use std::os::unix::fs::symlink;

use sysdeck_testutil::TempDir;

use super::*;

/// The user of the test, who owns what the test makes, as root owns the folders of `/`.
fn me(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

fn folder(dir: &TempDir, path: &str, mode: u32) {
    let here = dir.path().join(path);
    fs::create_dir_all(&here).unwrap();
    fs::set_permissions(&here, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn folders_of_root_that_nobody_else_writes_and_what_is_not_there_yet_are_plain() {
    let dir = TempDir::new("zfs-mountpoint");
    folder(&dir, "mnt", 0o755);
    folder(&dir, "mnt/data", 0o700);
    let owner = me(&dir);
    assert_eq!(plain_on_disk(dir.path(), "/mnt/data", owner), Ok(()));
    assert_eq!(plain_on_disk(dir.path(), "/mnt/new/deeper", owner), Ok(()));
    assert_eq!(plain_on_disk(dir.path(), "/nothing", owner), Ok(()));
    // The last folder is mounted over: whoever owns it does not matter.
    folder(&dir, "mnt/open", 0o777);
    assert_eq!(plain_on_disk(dir.path(), "/mnt/open", owner), Ok(()));
}

#[test]
fn a_link_anywhere_on_the_way_is_refused() {
    let dir = TempDir::new("zfs-mountpoint");
    folder(&dir, "mnt", 0o755);
    folder(&dir, "elsewhere", 0o755);
    symlink(dir.path().join("elsewhere"), dir.path().join("mnt/link")).unwrap();
    let owner = me(&dir);
    let said = plain_on_disk(dir.path(), "/mnt/link/data", owner).unwrap_err();
    assert!(said.contains("link"), "{said}");
    assert!(
        plain_on_disk(dir.path(), "/mnt/link", owner).is_err(),
        "the last part too"
    );
}

#[test]
fn a_folder_on_the_way_that_another_may_change_is_refused() {
    let dir = TempDir::new("zfs-mountpoint");
    for mode in [0o775, 0o757, 0o1777] {
        folder(&dir, "shared", mode);
        assert!(
            plain_on_disk(dir.path(), "/shared/data", me(&dir)).is_err(),
            "{mode:o}"
        );
    }
    folder(&dir, "shared", 0o755);
    // A folder of someone else than the owner that is asked for.
    let other = me(&dir).wrapping_add(1);
    assert!(plain_on_disk(dir.path(), "/shared/data", other).is_err());
    assert_eq!(plain_on_disk(dir.path(), "/shared/data", me(&dir)), Ok(()));
}

#[test]
fn a_part_that_cannot_be_looked_at_is_refused() {
    let dir = TempDir::new("zfs-mountpoint");
    fs::write(dir.path().join("file"), "").unwrap();
    // Below a plain file: the kernel says it is not a folder, not that it is not there.
    assert!(plain_on_disk(dir.path(), "/file/data", me(&dir)).is_err());
}
