use std::{
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Barrier, mpsc},
    thread,
};

use super::*;
use crate::{Folders, Watch, Wish, testing::TempDir, with};

fn wanted(name: &str) -> Entry {
    Entry::wanted(name, Wish::default())
}

fn names(path: &Path) -> Vec<String> {
    let mut all: Vec<_> = read(path).unwrap().into_iter().map(|e| e.name).collect();
    all.sort();
    all
}

#[test]
fn a_change_reads_what_is_there_and_writes_it_for_the_user_alone() {
    let home = TempDir::new();
    let path = home.path().join("deep/monitors");
    update(&path, |entries| with(entries, wanted("DP-1"))).unwrap();
    update(&path, |entries| with(entries, wanted("HDMI-1"))).unwrap();
    assert_eq!(names(&path), ["DP-1", "HDMI-1"]);
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&path), mode(path.parent().unwrap())), (0o600, 0o700));
    let left: Vec<_> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(left.iter().all(|n| !n.ends_with(".tmp")), "{left:?}");
}

#[test]
fn the_file_is_replaced_whole_and_never_written_in_place() {
    let home = TempDir::new();
    let path = home.path().join("monitors");
    update(&path, |entries| with(entries, wanted("DP-1"))).unwrap();
    let before = fs::metadata(&path).unwrap().ino();
    update(&path, |entries| with(entries, wanted("DP-2"))).unwrap();
    assert_ne!(before, fs::metadata(&path).unwrap().ino());
}

#[test]
fn two_programs_that_change_it_at_once_both_keep_their_change() {
    let home = TempDir::new();
    let path = Arc::new(home.path().join("monitors"));
    let start = Arc::new(Barrier::new(8));
    let writers: Vec<_> = (0..8)
        .map(|n| {
            let (path, start) = (Arc::clone(&path), Arc::clone(&start));
            thread::spawn(move || {
                start.wait();
                update(&path, |entries| {
                    // Slow enough that, without the turn, every one reads the old file.
                    thread::sleep(Duration::from_millis(15));
                    with(entries, wanted(&format!("M-{n}")))
                })
                .unwrap();
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap();
    }
    let expected: Vec<_> = (0..8).map(|n| format!("M-{n}")).collect();
    assert_eq!(names(&path), expected);
}

#[test]
fn a_change_that_has_to_wait_too_long_says_so_and_changes_nothing() {
    let home = TempDir::new();
    let path = Arc::new(home.path().join("monitors"));
    update(&path, |entries| with(entries, wanted("DP-1"))).unwrap();
    let (inside, held) = (mpsc::channel(), mpsc::channel::<()>());
    let holder = {
        let path = Arc::clone(&path);
        thread::spawn(move || {
            update(&path, |entries| {
                inside.0.send(()).unwrap();
                held.1.recv().unwrap();
                entries
            })
        })
    };
    inside.1.recv().unwrap();
    let late = update_within(
        &path,
        |entries| with(entries, wanted("LATE")),
        Duration::from_millis(60),
    );
    let error = late.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(error.to_string().contains("try again"), "{error}");
    held.0.send(()).unwrap();
    holder.join().unwrap().unwrap();
    assert_eq!(names(&path), ["DP-1"]);
}

#[test]
fn the_turn_is_given_back_when_the_change_panics() {
    let home = TempDir::new();
    let path = home.path().join("monitors");
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        let _ = update(&path, |_| panic!("the change failed"));
    }));
    assert!(panicked.is_err());
    update_within(
        &path,
        |entries| with(entries, wanted("DP-1")),
        Duration::from_millis(200),
    )
    .unwrap();
    assert_eq!(names(&path), ["DP-1"]);
}

#[test]
fn the_turn_is_given_back_when_the_write_fails_and_nothing_is_left() {
    let home = TempDir::new();
    let path = home.path().join("monitors");
    update(&path, |entries| with(entries, wanted("DP-1"))).unwrap();
    // The folder can be entered but not written: the lock file is there, the new file is not made.
    fs::set_permissions(home.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let failed = update(&path, |entries| with(entries, wanted("DP-2")));
    fs::set_permissions(home.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(failed.is_err());
    assert_eq!(names(&path), ["DP-1"]);
    let temporaries = fs::read_dir(home.path())
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".tmp")
        })
        .count();
    assert_eq!(temporaries, 0);
    update_within(
        &path,
        |entries| with(entries, wanted("DP-2")),
        Duration::from_millis(200),
    )
    .unwrap();
    assert_eq!(names(&path), ["DP-1", "DP-2"]);
}

#[test]
fn a_link_where_the_lock_or_the_temporary_file_goes_is_not_followed() {
    let home = TempDir::new();
    let path = home.path().join("monitors");
    let elsewhere = home.path().join("elsewhere");
    fs::write(&elsewhere, "keep").unwrap();
    symlink(&elsewhere, home.path().join(".monitors.lock")).unwrap();
    assert!(update(&path, |entries| entries).is_err());
    fs::remove_file(home.path().join(".monitors.lock")).unwrap();
    let temporary = home
        .path()
        .join(format!(".monitors.{}.tmp", std::process::id()));
    symlink(&elsewhere, &temporary).unwrap();
    assert!(update(&path, |entries| with(entries, wanted("DP-1"))).is_err());
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "keep");
}

#[test]
fn taking_the_turn_does_not_wake_the_compositor_and_a_change_does() {
    let home = TempDir::new();
    let folders = Folders {
        config: home.path().join("config"),
        session: home.path().join("session"),
    };
    let watch = Watch::of(&folders).unwrap();
    let path = folders.saved();
    let lock = lock_of(&path, &folders.config);
    drop(Turn::take_for(&lock, Duration::from_millis(50)).unwrap());
    assert!(
        !watch.wait(Duration::from_millis(100)),
        "a lock is no change"
    );
    update(&path, |entries| with(entries, wanted("DP-1"))).unwrap();
    assert!(watch.wait(Duration::from_millis(500)));
}

#[test]
fn the_same_turn_is_taken_by_whoever_changes_the_same_file() {
    let home = TempDir::new();
    let path = home.path().join("monitors");
    let held = lock_of(&path, home.path());
    let _held = Turn::take_for(&held, Duration::from_millis(50)).unwrap();
    let late = update_within(&path, |entries| entries, Duration::from_millis(50));
    assert_eq!(late.unwrap_err().kind(), io::ErrorKind::TimedOut);
}
