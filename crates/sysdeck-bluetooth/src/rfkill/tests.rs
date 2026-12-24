use std::fs;

use sysdeck_testutil::TempDir;

use super::*;

#[test]
fn the_event_is_the_one_the_kernel_reads_to_unblock_every_bluetooth_radio() {
    // idx 0, type 2 (Bluetooth), op 3 (change all), soft 0, hard 0.
    assert_eq!(event(false), [0, 0, 0, 0, 2, 3, 0, 0]);
}

#[test]
fn blocking_sets_the_soft_byte() {
    assert_eq!(event(true), [0, 0, 0, 0, 2, 3, 1, 0]);
}

#[test]
fn unblocking_writes_the_event_to_the_file() {
    let folder = TempDir::new("rfkill");
    let file = folder.path().join("rfkill");
    fs::write(&file, b"").unwrap_or_default();
    assert_eq!(set_blocked(&file, false).map_err(|e| e.kind()), Ok(()));
    assert_eq!(fs::read(&file).ok(), Some(vec![0, 0, 0, 0, 2, 3, 0, 0]));
}

#[test]
fn a_file_that_is_not_there_is_an_error_and_is_not_made() {
    let folder = TempDir::new("rfkill");
    let file = folder.path().join("missing");
    assert_eq!(
        set_blocked(&file, false).map_err(|e| e.kind()),
        Err(io::ErrorKind::NotFound)
    );
    assert!(!file.exists());
}
