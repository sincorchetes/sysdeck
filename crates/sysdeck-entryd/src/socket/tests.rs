use std::{
    os::unix::fs::MetadataExt,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

use super::*;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-entryd-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn uid(&self) -> u32 {
        fs::metadata(&self.0).unwrap().uid()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_socket_is_for_its_owner_alone_and_the_kernel_says_who_connects() {
    let folder = Folder::new();
    let path = folder.0.join("entry.sock");

    let listener = bind(&path, folder.uid()).unwrap();
    let _greeter = UnixStream::connect(&path).unwrap();
    let (connection, _) = listener.accept().unwrap();

    let made = fs::metadata(&path).unwrap();
    assert_eq!(made.permissions().mode() & 0o777, MODE);
    assert_eq!(made.uid(), folder.uid());
    assert_eq!(peer_uid(&connection).unwrap(), folder.uid());
}

#[test]
fn a_connection_that_waits_is_seen_and_none_is_waited_for_only_so_long() {
    let folder = Folder::new();
    let path = folder.0.join("entry.sock");
    let listener = bind(&path, folder.uid()).unwrap();
    let wait = Duration::from_millis(20);

    let before = Instant::now();
    assert!(!arrives(&listener, wait).unwrap());
    assert!(before.elapsed() >= wait);

    let _greeter = UnixStream::connect(&path).unwrap();
    assert!(arrives(&listener, wait).unwrap());
}

#[test]
fn a_socket_left_behind_is_replaced() {
    let folder = Folder::new();
    let path = folder.0.join("entry.sock");
    drop(bind(&path, folder.uid()).unwrap());

    assert!(bind(&path, folder.uid()).is_ok());
}

#[test]
fn anything_else_in_its_place_is_left_alone() {
    let folder = Folder::new();
    let path = folder.0.join("entry.sock");
    fs::write(&path, "mine").unwrap();

    assert!(bind(&path, folder.uid()).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
    // And a place that cannot be looked at is an error.
    assert!(bind(&path.join("under-a-file"), folder.uid()).is_err());
}
