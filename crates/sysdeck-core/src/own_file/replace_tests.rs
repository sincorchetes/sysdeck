//! A file of settings written in place: never empty or cut, one writer at a time.

use std::{os::unix::fs::symlink, sync::mpsc, thread, time::Duration};

use sysdeck_testutil::TempDir;

use super::*;

fn file_with(dir: &TempDir, text: &str) -> PathBuf {
    let path = dir.path().join("90-sysdeck.conf");
    fs::write(&path, text).unwrap();
    path
}

#[test]
fn a_shorter_and_a_longer_text_are_what_the_file_holds_afterwards() {
    let dir = TempDir::new("own-replace");
    let path = file_with(
        &dir,
        "kernel.kptr_restrict = 2\nkernel.yama.ptrace_scope = 1\n",
    );
    replace(&path, "vm.swappiness = 10\n").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "vm.swappiness = 10\n");
    let longer = "a = 1\n".repeat(500);
    replace(&path, &longer).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), longer);
    replace(&path, "").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "");
}

#[test]
fn the_room_is_taken_without_changing_the_size() {
    use std::os::unix::fs::MetadataExt;
    let dir = TempDir::new("own-replace");
    let path = file_with(&dir, "");
    let file = OpenOptions::new().write(true).open(&path).unwrap();
    // Some file systems (ZFS) cannot take room ahead, and give an empty file a block.
    let probe = File::create(dir.path().join("probe")).unwrap();
    let flags = rustix::fs::FallocateFlags::KEEP_SIZE;
    if rustix::fs::fallocate(&probe, flags, 0, 4096) == Err(rustix::io::Errno::OPNOTSUPP) {
        eprintln!("this file system takes no room ahead: nothing to check");
        return;
    }
    let empty = file.metadata().unwrap().blocks();
    reserve(&file, 0).unwrap();
    assert_eq!(
        file.metadata().unwrap().blocks(),
        empty,
        "nothing is taken for nothing"
    );
    reserve(&file, 1 << 20).unwrap();
    let meta = file.metadata().unwrap();
    assert_eq!(meta.len(), 0);
    assert!(meta.blocks() * 512 >= 1 << 20, "{} blocks", meta.blocks());
}

#[test]
fn nothing_is_made_beside_the_file() {
    let dir = TempDir::new("own-replace");
    let path = file_with(&dir, "x = 1\n");
    replace(&path, "y = 2\n").unwrap();
    let names: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(names.len(), 1);
}

#[test]
fn a_file_that_is_not_there_or_a_link_is_refused() {
    let dir = TempDir::new("own-replace");
    assert!(replace(&dir.path().join("gone.conf"), "x = 1\n").is_err());
    assert!(!dir.path().join("gone.conf").exists(), "it is never made");
    let target = file_with(&dir, "kept = 1\n");
    let link = dir.path().join("link.conf");
    symlink(&target, &link).unwrap();
    assert!(replace(&link, "x = 1\n").is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), "kept = 1\n");
}

#[test]
fn a_writer_waits_for_the_one_that_holds_the_file() {
    let dir = TempDir::new("own-replace");
    let path = file_with(&dir, "old = 1\n");
    let holder = File::open(&path).unwrap();
    rustix::fs::flock(&holder, rustix::fs::FlockOperation::LockExclusive).unwrap();
    let (done, finished) = mpsc::channel();
    let writer = {
        let path = path.clone();
        thread::spawn(move || {
            let result = replace(&path, "new = 2\n");
            done.send(()).unwrap();
            result
        })
    };
    assert!(
        finished.recv_timeout(Duration::from_millis(300)).is_err(),
        "it wrote while another held the file"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "old = 1\n");
    drop(holder);
    writer.join().unwrap().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new = 2\n");
}
