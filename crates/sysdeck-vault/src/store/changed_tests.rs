//! A write that finds the file changed since it was read: the lost update of two keyring
//! services, or of one and the user's own hand.

use std::{
    os::unix::fs::PermissionsExt,
    sync::{Arc, Barrier},
    thread,
    time::Duration,
};

use sysdeck_testutil::TempDir;

use super::*;

fn vault_in(dir: &TempDir) -> (PathBuf, Stamp) {
    let file = path(dir.path(), "main").unwrap();
    let seen = create(&file, b"first").unwrap();
    (file, seen)
}

#[test]
fn a_file_as_it_was_read_is_written_and_the_new_stamp_is_the_one_to_use_next() {
    let dir = TempDir::new("vault");
    let (file, seen) = vault_in(&dir);
    assert_eq!(read_stamped(&file).unwrap().unwrap().1, seen);
    let second = write_if_unchanged(&file, b"second", &seen).unwrap();
    assert_eq!(
        read_stamped(&file).unwrap().unwrap(),
        (b"second".to_vec(), second.clone())
    );
    write_if_unchanged(&file, b"third", &second).unwrap();
    assert_eq!(read(&file).unwrap().unwrap(), b"third");
    assert_eq!(fs::read(sibling(&file, "bak")).unwrap(), b"second");
    assert!(!sibling(&file, "tmp").exists());
}

#[test]
fn another_writer_in_between_is_not_overwritten() {
    let dir = TempDir::new("vault");
    let (file, seen) = vault_in(&dir);
    // The other program wrote the same way this one does, after the first read.
    write(&file, b"theirs").unwrap();
    let refused = write_if_unchanged(&file, b"mine", &seen);
    assert!(matches!(refused, Err(Error::Changed)));
    assert_eq!(read(&file).unwrap().unwrap(), b"theirs");
    assert!(!sibling(&file, "tmp").exists());
}

#[test]
fn a_write_in_place_of_the_same_size_is_seen_by_the_content() {
    let dir = TempDir::new("vault");
    let (file, seen) = vault_in(&dir);
    let meta_before = fs::metadata(&file).unwrap();
    fs::write(&file, b"FIRST").unwrap();
    assert_eq!(meta_before.len(), fs::metadata(&file).unwrap().len());
    let refused = write_if_unchanged(&file, b"mine", &seen);
    assert!(matches!(refused, Err(Error::Changed)));
    assert_eq!(read(&file).unwrap().unwrap(), b"FIRST");
}

#[test]
fn another_file_with_the_same_content_is_another_file() {
    let dir = TempDir::new("vault");
    let (file, seen) = vault_in(&dir);
    let copy = dir.path().join("copy");
    fs::write(&copy, b"first").unwrap();
    fs::set_permissions(&copy, fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(&copy, &file).unwrap();
    let refused = write_if_unchanged(&file, b"mine", &seen);
    assert!(matches!(refused, Err(Error::Changed)));
}

#[test]
fn a_file_taken_away_is_not_made_again_by_a_write() {
    let dir = TempDir::new("vault");
    let (file, seen) = vault_in(&dir);
    fs::remove_file(&file).unwrap();
    let refused = write_if_unchanged(&file, b"mine", &seen);
    assert!(matches!(refused, Err(Error::Changed)));
    assert!(!file.exists());
}

#[test]
fn a_writer_waits_for_the_one_that_holds_the_lock_and_then_looks_again() {
    let dir = TempDir::new("vault");
    let (file, seen) = vault_in(&dir);
    let turn = Turn::take(&sibling(&file, "lock")).unwrap();
    let started = Arc::new(Barrier::new(2));
    let writer = {
        let (file, started) = (file.clone(), Arc::clone(&started));
        thread::spawn(move || {
            started.wait();
            write_if_unchanged(&file, b"mine", &seen)
        })
    };
    started.wait();
    thread::sleep(Duration::from_millis(150));
    assert!(!writer.is_finished(), "the writer waits for the lock");
    // The holder of the lock writes meanwhile, and lets go.
    write(&file, b"theirs").unwrap();
    drop(turn);
    assert!(matches!(writer.join().unwrap(), Err(Error::Changed)));
    assert_eq!(read(&file).unwrap().unwrap(), b"theirs");
}

#[test]
fn the_wait_for_the_lock_is_bounded_and_the_lock_goes_with_its_holder() {
    let dir = TempDir::new("vault");
    let lock = dir.path().join("x.lock");
    let held = Turn::take_for(&lock, Duration::from_millis(50)).unwrap();
    let late = Turn::take_for(&lock, Duration::from_millis(50))
        .err()
        .unwrap();
    assert_eq!(
        late.raw_os_error(),
        Some(rustix::io::Errno::WOULDBLOCK.raw_os_error())
    );
    drop(held);
    assert!(Turn::take_for(&lock, Duration::from_millis(50)).is_ok());
}

#[test]
fn what_is_not_a_regular_file_is_not_a_vault() {
    let dir = TempDir::new("vault");
    let fifo = path(dir.path(), "main").unwrap();
    rustix::fs::mknodat(
        rustix::fs::CWD,
        &fifo,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    assert!(matches!(read_stamped(&fifo), Err(Error::Unsafe)));
}
