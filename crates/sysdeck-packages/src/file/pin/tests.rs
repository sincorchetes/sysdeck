use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
};

use sysdeck_testutil::TempDir;

use super::*;

fn trust() -> Trust {
    Trust::through(&std::env::temp_dir())
}

fn mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn pinned(dir: &TempDir) -> (PathBuf, Pin) {
    let file = dir.path().join("a.deb");
    fs::write(&file, "package").unwrap();
    mode(&file, 0o644);
    let pin = Pin::take(&file, &trust()).unwrap();
    (file, pin)
}

#[test]
fn a_file_that_was_not_touched_verifies() {
    let dir = TempDir::new("pin");
    let (file, pin) = pinned(&dir);
    assert_eq!(pin.verify(&file), Ok(()));
    assert_eq!(pin, Pin::take(&file, &trust()).unwrap());
}

#[test]
fn the_same_text_gives_the_same_digest_and_another_text_another() {
    let dir = TempDir::new("pin");
    let (_, pin) = pinned(&dir);
    let other = dir.path().join("b.deb");
    fs::write(&other, "package").unwrap();
    mode(&other, 0o644);
    assert_eq!(pin.digest, Pin::take(&other, &trust()).unwrap().digest);
    fs::write(&other, "packagf").unwrap();
    assert_ne!(pin.digest, Pin::take(&other, &trust()).unwrap().digest);
}

#[test]
fn a_file_written_in_place_after_it_was_pinned_is_refused() {
    let dir = TempDir::new("pin");
    let (file, pin) = pinned(&dir);
    // The same size, so only the content, the times and the digest tell.
    fs::write(&file, "pack4ge").unwrap();
    assert_eq!(pin.verify(&file), Err(Problem::Changed));
}

#[test]
fn a_file_swapped_by_a_rename_after_it_was_pinned_is_refused() {
    let dir = TempDir::new("pin");
    let (file, pin) = pinned(&dir);
    let other = dir.path().join("other");
    fs::write(&other, "package").unwrap();
    fs::rename(&other, &file).unwrap();
    assert_eq!(pin.verify(&file), Err(Problem::Changed));
}

#[test]
fn a_file_that_changes_while_it_is_hashed_is_refused() {
    let dir = TempDir::new("pin");
    let file = dir.path().join("a.deb");
    fs::write(&file, "package").unwrap();
    let swapped = Pin::take_with(&file, &trust(), || {
        fs::write(&file, "package, longer").unwrap()
    });
    assert_eq!(swapped.map(|_| ()), Err(Problem::Changed));
}

#[test]
fn a_file_replaced_by_a_link_is_refused() {
    let dir = TempDir::new("pin");
    let (file, pin) = pinned(&dir);
    let real = dir.path().join("real");
    fs::write(&real, "package").unwrap();
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(&real, &file).unwrap();
    assert_eq!(pin.verify(&file), Err(Problem::Missing));
}

#[test]
fn a_folder_replaced_by_a_link_is_refused() {
    let dir = TempDir::new("pin");
    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("a.deb"), "package").unwrap();
    let pin = Pin::take(&sub.join("a.deb"), &trust()).unwrap();
    fs::rename(&sub, dir.path().join("moved")).unwrap();
    std::os::unix::fs::symlink("moved", &sub).unwrap();
    assert_eq!(pin.verify(&sub.join("a.deb")), Err(Problem::Unsafe));
}

#[test]
fn a_folder_that_others_can_write_is_refused_group_and_world() {
    for open in [0o770, 0o707, 0o777] {
        let dir = TempDir::new("pin");
        let sub = dir.path().join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("a.deb"), "package").unwrap();
        mode(&sub, open);
        let found = Pin::take(&sub.join("a.deb"), &trust());
        assert_eq!(found.map(|_| ()), Err(Problem::Unsafe), "{open:o}");
        mode(&sub, 0o750);
        assert!(Pin::take(&sub.join("a.deb"), &trust()).is_ok(), "{open:o}");
    }
}

#[test]
fn the_folders_that_are_trusted_are_the_one_named_and_those_above_it_and_no_others() {
    let dir = TempDir::new("pin");
    let open = dir.path().join("open");
    let inner = open.join("inner");
    fs::create_dir_all(&inner).unwrap();
    let file = inner.join("a.deb");
    fs::write(&file, "package").unwrap();
    mode(&open, 0o770);
    let through = |folder: &Path| Pin::take(&file, &Trust::through(folder)).map(|_| ());
    // Trusted down to `open`, the folder that the group can write is not looked at.
    assert_eq!(through(&open), Ok(()));
    assert_eq!(through(&inner), Ok(()));
    // Trusted only down to the folder above it, it is, and it is refused.
    assert_eq!(through(dir.path()), Err(Problem::Unsafe));
    // Nothing trusted, and no account that says a group is private: the folder is refused.
    let nothing = Trust::through(Path::new("/"));
    assert_eq!(Pin::take(&file, &nothing).map(|_| ()), Err(Problem::Unsafe));
}

#[test]
fn a_file_of_root_is_taken_as_the_users_own_is() {
    let root_owned = ["/etc/passwd", "/etc/group", "/etc/hosts", "/etc/fstab"]
        .into_iter()
        .map(Path::new)
        .find(|path| {
            fs::symlink_metadata(path)
                .is_ok_and(|m| m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0)
        });
    let Some(file) = root_owned else {
        return;
    };
    assert!(Pin::take(file, &Trust::default()).is_ok(), "{file:?}");
}

#[test]
fn a_file_that_others_can_write_is_refused_group_and_world() {
    let dir = TempDir::new("pin");
    let (file, _) = pinned(&dir);
    // No accounts say that its group is private, so a group that can write is anyone's.
    for open in [0o664, 0o666, 0o646, 0o620] {
        mode(&file, open);
        let taken = Pin::take(&file, &trust()).map(|_| ());
        assert_eq!(taken, Err(Problem::Unsafe), "{open:o}");
    }
    mode(&file, 0o644);
    assert!(Pin::take(&file, &trust()).is_ok());
}

#[test]
fn what_is_not_a_regular_file_is_refused_without_waiting() {
    let dir = TempDir::new("pin");
    let fifo = dir.path().join("a.deb");
    rustix::fs::mknodat(
        rustix::fs::CWD,
        &fifo,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    assert_eq!(
        Pin::take(&fifo, &trust()).map(|_| ()),
        Err(Problem::Missing)
    );
    assert_eq!(
        Pin::take(dir.path(), &trust()).map(|_| ()),
        Err(Problem::Missing)
    );
}

#[test]
fn a_file_bigger_than_the_bound_is_refused_before_it_is_read() {
    let dir = TempDir::new("pin");
    let file = dir.path().join("a.deb");
    fs::File::create(&file)
        .unwrap()
        .set_len(MAX_BYTES + 1)
        .unwrap();
    assert_eq!(Pin::take(&file, &trust()).map(|_| ()), Err(Problem::Kind));
    // The same with a bound that a small file reaches: the most is taken, one more is not.
    let small = trust().at_most(100);
    fs::write(&file, vec![1; 100]).unwrap();
    assert!(Pin::take(&file, &small).is_ok());
    fs::write(&file, vec![1; 101]).unwrap();
    assert_eq!(Pin::take(&file, &small).map(|_| ()), Err(Problem::Kind));
}

#[test]
fn a_file_that_grows_while_it_is_read_is_cut_at_the_bound_over_several_blocks() {
    let dir = TempDir::new("pin");
    let file = dir.path().join("a.deb");
    let size = BLOCK * 2 + 5;
    fs::write(&file, vec![7; size]).unwrap();
    let hashed = |most: usize| hash(fs::File::open(&file).unwrap(), most as u64);
    assert!(hashed(size).is_ok());
    assert_eq!(hashed(size - 1), Err(Problem::Kind));
    assert_eq!(hashed(BLOCK), Err(Problem::Kind));
}

#[test]
fn a_path_that_is_not_plain_is_refused() {
    let dir = TempDir::new("pin");
    let name = dir.path().file_name().unwrap().to_str().unwrap().to_owned();
    let (up, relative) = (dir.path().join("../a.deb"), "a.deb".into());
    let again = dir.path().join("..").join(&name).join("a.deb");
    for bad in [up, relative, again] {
        let found = Pin::take(&bad, &trust());
        assert_eq!(found.map(|_| ()), Err(Problem::Path), "{bad:?}");
    }
}
