use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    panic::{AssertUnwindSafe, catch_unwind},
};

use sysdeck_testutil::TempDir;

use super::*;

const SHORT: Duration = Duration::from_millis(60);

#[test]
fn the_turn_is_one_at_a_time_and_goes_with_whoever_holds_it() {
    let dir = TempDir::new("turn");
    let lock = dir.path().join(".x.lock");
    let held = Turn::take_for(&lock, SHORT).unwrap();
    let late = Turn::take_for(&lock, SHORT).err().unwrap();
    assert_eq!(late.kind(), io::ErrorKind::TimedOut);
    assert!(late.to_string().contains("try again"), "{late}");
    drop(held);
    assert!(Turn::take_for(&lock, SHORT).is_ok());
}

#[test]
fn the_wait_is_bounded_but_a_turn_that_ends_meanwhile_is_taken() {
    let dir = TempDir::new("turn");
    let lock = dir.path().join(".x.lock");
    let held = Turn::take_for(&lock, SHORT).unwrap();
    let ends = thread::spawn(move || {
        thread::sleep(Duration::from_millis(80));
        drop(held);
    });
    assert!(Turn::take_for(&lock, Duration::from_secs(5)).is_ok());
    ends.join().unwrap();
}

#[test]
fn the_turn_is_given_back_when_the_holder_panics() {
    let dir = TempDir::new("turn");
    let lock = dir.path().join(".x.lock");
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        let _turn = Turn::take_for(&lock, SHORT).unwrap();
        panic!("the change failed");
    }));
    assert!(panicked.is_err());
    assert!(Turn::take_for(&lock, SHORT).is_ok());
}

#[test]
fn the_lock_file_is_the_users_and_a_link_is_not_followed() {
    let dir = TempDir::new("turn");
    let lock = dir.path().join(".x.lock");
    drop(Turn::take(&lock).unwrap());
    assert_eq!(
        fs::metadata(&lock).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let elsewhere = dir.path().join("elsewhere");
    fs::write(&elsewhere, "keep").unwrap();
    let linked = dir.path().join(".y.lock");
    symlink(&elsewhere, &linked).unwrap();
    assert!(Turn::take_for(&linked, SHORT).is_err());
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "keep");
}
