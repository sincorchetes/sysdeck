#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use sysdeck_testutil::TempDir;

use super::*;

fn folder() -> (TempDir, StateDir) {
    let dir = TempDir::new("guest-run-statedir");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let state = StateDir::open(dir.path()).unwrap();
    (dir, state)
}

fn mkfifo(path: &Path) {
    // Made without starting a program: a program that is forked while another test holds a lock would
    // keep that lock alive for the moment between the fork and the exec.
    rustix::fs::mknodat(
        rustix::fs::CWD,
        path,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
}

#[test]
fn only_a_folder_of_the_unit_that_others_cannot_write_in_is_opened() {
    let dir = TempDir::new("guest-run-open");
    for (mode, opens) in [
        (0o700, true),
        (0o750, true),
        (0o755, true),
        (0o770, false),
        (0o707, false),
        (0o777, false),
        (0o720, false),
        (0o702, false),
    ] {
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(mode)).unwrap();
        let opened = StateDir::open(dir.path());
        assert_eq!(opened.is_ok(), opens, "{mode:o}");
        if !opens {
            assert_eq!(opened.err(), Some(FsError::Unsafe));
        }
    }
    // The folder of everybody's temporary files is writable by others, sticky or not.
    assert_eq!(
        StateDir::open(Path::new("/tmp")).err(),
        Some(FsError::Unsafe)
    );
}

#[test]
fn a_link_a_file_or_nothing_is_not_a_folder() {
    let dir = TempDir::new("guest-run-open");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let real = dir.path().join("real");
    fs::create_dir(&real).unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o700)).unwrap();
    symlink(&real, dir.path().join("link")).unwrap();
    fs::write(dir.path().join("file"), b"x").unwrap();
    assert!(StateDir::open(&real).is_ok());
    for path in ["link", "file", "missing"] {
        assert!(StateDir::open(&dir.path().join(path)).is_err(), "{path}");
    }
}

#[test]
fn a_folder_of_another_user_is_not_opened() {
    // Only where the test does not run as the owner of these: root's folders, for a user who is not root.
    if geteuid().as_raw() == 0 {
        return;
    }
    assert_eq!(
        StateDir::open(Path::new("/usr")).err(),
        Some(FsError::Unsafe)
    );
}

#[test]
fn a_name_is_plain_and_never_a_path() {
    let (_dir, state) = folder();
    let long = "a".repeat(129);
    for name in ["", ".", "..", "a/b", "/a", "a\0b", "a b", "é", "a\n", &long] {
        assert_eq!(state.read(name, 10), Err(FsError::Name), "{name:?}");
        assert_eq!(state.remove(name), Err(FsError::Name), "{name:?}");
        assert_eq!(state.rename(name, "x"), Err(FsError::Name), "{name:?}");
        assert_eq!(state.rename("x", name), Err(FsError::Name), "{name:?}");
        assert_eq!(state.lock(name).err(), Some(FsError::Name), "{name:?}");
        assert_eq!(state.is_locked(name), Err(FsError::Name), "{name:?}");
    }
    for name in ["a", "1.frozen", "run-1_x.lock", &"a".repeat(128)] {
        assert!(plain_name(name).is_ok(), "{name}");
    }
}

#[test]
fn a_file_is_read_whole_up_to_the_bound_and_a_missing_one_is_none() {
    let (dir, state) = folder();
    fs::write(dir.path().join("t"), b"abc").unwrap();
    assert_eq!(state.read("t", 3).unwrap().as_deref(), Some("abc"));
    assert_eq!(state.read("t", 2), Err(FsError::TooLarge));
    assert_eq!(state.read("t", 0), Err(FsError::TooLarge));
    assert_eq!(state.read("missing", 3), Ok(None));
    fs::write(dir.path().join("empty"), b"").unwrap();
    assert_eq!(state.read("empty", 0).unwrap().as_deref(), Some(""));
    fs::write(dir.path().join("bad"), [0xff, 0xfe]).unwrap();
    assert!(state.read("bad", 10).is_err());
}

#[test]
fn what_is_not_a_regular_file_is_not_read_and_a_pipe_does_not_hold_it() {
    let (dir, state) = folder();
    fs::write(dir.path().join("target"), b"secret").unwrap();
    symlink(dir.path().join("target"), dir.path().join("link")).unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    mkfifo(&dir.path().join("pipe"));
    for name in ["link", "sub", "pipe"] {
        assert_eq!(state.read(name, 100), Err(FsError::NotRegular), "{name}");
        assert_eq!(state.is_locked(name), Err(FsError::NotRegular), "{name}");
    }
}

#[test]
fn the_names_are_listed_without_the_dots_and_not_the_ones_that_are_not_text() {
    let (dir, state) = folder();
    for name in ["b", "a", "c.lock"] {
        fs::write(dir.path().join(name), b"").unwrap();
    }
    fs::write(
        dir.path().join(std::ffi::OsStr::from_bytes(b"bad\xff")),
        b"",
    )
    .unwrap();
    let mut names = state.names(10).unwrap();
    names.sort();
    assert_eq!(names, ["a", "b", "c.lock"]);
    assert_eq!(state.names(3).unwrap().len(), 3);
    assert_eq!(state.names(2), Err(FsError::TooMany));
}

#[test]
fn a_file_is_removed_and_renamed_by_name_and_a_link_is_not_followed() {
    let (dir, state) = folder();
    let victim = dir.path().join("victim");
    fs::write(&victim, b"keep").unwrap();
    symlink(&victim, dir.path().join("l")).unwrap();
    fs::write(dir.path().join("a"), b"1").unwrap();
    state.rename("a", "b").unwrap();
    assert!(!dir.path().join("a").exists());
    assert_eq!(fs::read(dir.path().join("b")).unwrap(), b"1");
    state.remove("l").unwrap();
    assert_eq!(fs::read(&victim).unwrap(), b"keep");
    assert!(matches!(state.remove("l"), Err(FsError::Io(_))));
    assert!(matches!(state.rename("nothing", "x"), Err(FsError::Io(_))));
}

#[test]
fn the_lock_is_held_while_it_lives_and_a_second_one_waits_for_nobody() {
    let (_dir, state) = folder();
    assert_eq!(state.is_locked("run.lock"), Ok(false));
    let held = state.lock("run.lock").unwrap();
    assert_eq!(state.is_locked("run.lock"), Ok(true));
    assert_eq!(state.lock("run.lock").err(), Some(FsError::Busy));
    drop(held);
    assert_eq!(state.is_locked("run.lock"), Ok(false));
    // Asking whether it is held leaves nothing held.
    assert!(state.lock("run.lock").is_ok());
}

#[test]
fn a_lock_is_made_with_a_mode_of_its_own_and_a_link_in_its_place_is_refused() {
    let (dir, state) = folder();
    let _held = state.lock("a.lock").unwrap();
    let mode = fs::metadata(dir.path().join("a.lock"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    symlink(dir.path().join("a.lock"), dir.path().join("b.lock")).unwrap();
    assert_eq!(state.lock("b.lock").err(), Some(FsError::NotRegular));
}

#[test]
fn a_file_that_cannot_be_opened_is_an_error_and_not_a_missing_one() {
    // Root opens anything, so there is nothing to refuse it with.
    if geteuid().as_raw() == 0 {
        return;
    }
    let (dir, state) = folder();
    let path = dir.path().join("closed");
    fs::write(&path, b"x").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    assert!(matches!(state.read("closed", 10), Err(FsError::Io(_))));
    assert!(matches!(state.is_locked("closed"), Err(FsError::Io(_))));
    assert_eq!(state.read("missing", 10), Ok(None));
    assert_eq!(state.is_locked("missing"), Ok(false));
}

#[test]
fn the_fd_of_a_lock_and_of_the_folder_do_not_pass_to_a_program_that_is_started() {
    // A program started while a run holds its lock would keep the lock alive after the run is over, and
    // the next run would find the id busy for no reason.
    let (_dir, state) = folder();
    let lock = state.lock("run.lock").unwrap();
    for fd in [&lock._fd, &state.fd] {
        let flags = rustix::io::fcntl_getfd(fd).unwrap();
        assert!(flags.contains(rustix::io::FdFlags::CLOEXEC));
    }
}
