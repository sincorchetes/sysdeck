#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use sysdeck_testutil::TempDir;

use super::*;

fn folder() -> (TempDir, StateDir) {
    let dir = TempDir::new("guest-run-atomic");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let state = StateDir::open(dir.path()).unwrap();
    (dir, state)
}

fn mode_of(dir: &TempDir, name: &str) -> u32 {
    fs::metadata(dir.path().join(name))
        .unwrap()
        .permissions()
        .mode()
        & 0o777
}

fn names(dir: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn the_text_is_the_whole_content_with_the_mode_asked_and_nothing_else_is_left() {
    let (dir, state) = folder();
    state
        .write_atomic("a", b"first, and longer", 0o600)
        .unwrap();
    assert_eq!(
        fs::read(dir.path().join("a")).unwrap(),
        b"first, and longer"
    );
    assert_eq!(mode_of(&dir, "a"), 0o600);
    state.write_atomic("a", b"2nd", 0o644).unwrap();
    assert_eq!(fs::read(dir.path().join("a")).unwrap(), b"2nd");
    assert_eq!(mode_of(&dir, "a"), 0o644);
    state.write_atomic("empty", b"", 0o600).unwrap();
    assert_eq!(fs::read(dir.path().join("empty")).unwrap(), b"");
    assert_eq!(names(&dir), ["a", "empty"]);
}

#[test]
fn a_name_that_is_not_plain_or_is_too_long_to_be_staged_writes_nothing() {
    let (dir, state) = folder();
    for name in ["", "a/b", "..", &"a".repeat(101)] {
        assert_eq!(
            state.write_atomic(name, b"x", 0o600),
            Err(FsError::Name),
            "{name:?}"
        );
    }
    state.write_atomic(&"a".repeat(100), b"x", 0o600).unwrap();
    assert_eq!(names(&dir).len(), 1);
}

/// Each step, in order, and a failure at a chosen one.
struct Faulty<'a> {
    inner: &'a StateDir,
    steps: RefCell<Vec<&'static str>>,
    fail_at: Option<&'static str>,
}

impl Faulty<'_> {
    fn step(&self, name: &'static str) -> Result<(), FsError> {
        self.steps.borrow_mut().push(name);
        if self.fail_at == Some(name) {
            return Err(FsError::Io(28));
        }
        Ok(())
    }
}

impl Steps for Faulty<'_> {
    type File = File;
    fn create(&self, name: &str, mode: u32) -> Result<File, FsError> {
        self.step("create")?;
        self.inner.create(name, mode)
    }
    fn write(&self, file: &mut File, bytes: &[u8]) -> Result<(), FsError> {
        self.step("write")?;
        self.inner.write(file, bytes)
    }
    fn sync_file(&self, file: &File) -> Result<(), FsError> {
        self.step("sync_file")?;
        self.inner.sync_file(file)
    }
    fn rename(&self, from: &str, to: &str) -> Result<(), FsError> {
        self.step("rename")?;
        Steps::rename(self.inner, from, to)
    }
    fn sync_dir(&self) -> Result<(), FsError> {
        self.step("sync_dir")?;
        self.inner.sync_dir()
    }
    fn unlink(&self, name: &str) -> Result<(), FsError> {
        self.step("unlink")?;
        Steps::unlink(self.inner, name)
    }
}

fn through(
    state: &StateDir,
    fail_at: Option<&'static str>,
) -> (Result<(), FsError>, Vec<&'static str>) {
    let faulty = Faulty {
        inner: state,
        steps: RefCell::new(Vec::new()),
        fail_at,
    };
    let result = write_atomic_with(&faulty, "t", b"NEW", 0o600);
    (result, faulty.steps.into_inner())
}

#[test]
fn the_steps_are_these_and_in_this_order() {
    let (dir, state) = folder();
    let (result, steps) = through(&state, None);
    assert_eq!(result, Ok(()));
    assert_eq!(
        steps,
        ["create", "write", "sync_file", "rename", "sync_dir"]
    );
    assert_eq!(fs::read(dir.path().join("t")).unwrap(), b"NEW");
}

#[test]
fn a_failure_before_the_rename_leaves_the_old_content_whole_and_no_temporary() {
    for failing in ["create", "write", "sync_file", "rename"] {
        let (dir, state) = folder();
        fs::write(dir.path().join("t"), b"OLD, whole").unwrap();
        let (result, steps) = through(&state, Some(failing));
        assert_eq!(result, Err(FsError::Io(28)), "{failing}");
        assert_eq!(
            fs::read(dir.path().join("t")).unwrap(),
            b"OLD, whole",
            "{failing}"
        );
        assert_eq!(names(&dir), ["t"], "{failing}");
        // The steps that came after the failure were not made, but the temporary was removed.
        assert_eq!(
            steps.last().copied(),
            Some(if failing == "create" {
                "create"
            } else {
                "unlink"
            })
        );
    }
}

#[test]
fn a_failure_of_the_last_step_says_so_and_the_new_content_is_in_place() {
    let (dir, state) = folder();
    fs::write(dir.path().join("t"), b"OLD").unwrap();
    let (result, steps) = through(&state, Some("sync_dir"));
    assert_eq!(result, Err(FsError::Io(28)));
    assert_eq!(steps.last().copied(), Some("sync_dir"));
    assert_eq!(fs::read(dir.path().join("t")).unwrap(), b"NEW");
    assert_eq!(names(&dir), ["t"]);
}

#[test]
fn a_temporary_that_a_dead_run_left_is_replaced_once() {
    let (dir, state) = folder();
    fs::write(dir.path().join("t"), b"OLD").unwrap();
    fs::write(dir.path().join("t.new"), b"half").unwrap();
    state.write_atomic("t", b"NEW", 0o600).unwrap();
    assert_eq!(fs::read(dir.path().join("t")).unwrap(), b"NEW");
    assert_eq!(names(&dir), ["t"]);
}

#[test]
fn a_link_where_the_temporary_goes_is_removed_and_what_it_pointed_to_is_not_touched() {
    let (dir, state) = folder();
    let victim = dir.path().join("victim");
    fs::write(&victim, b"keep").unwrap();
    symlink(&victim, dir.path().join("t.new")).unwrap();
    state.write_atomic("t", b"NEW", 0o600).unwrap();
    assert_eq!(fs::read(&victim).unwrap(), b"keep");
    assert_eq!(fs::read(dir.path().join("t")).unwrap(), b"NEW");
    assert_eq!(names(&dir), ["t", "victim"]);
}

#[test]
fn a_link_as_the_target_is_replaced_and_what_it_pointed_to_is_not_written() {
    let (dir, state) = folder();
    let victim = dir.path().join("victim");
    fs::write(&victim, b"keep").unwrap();
    symlink(&victim, dir.path().join("t")).unwrap();
    state.write_atomic("t", b"NEW", 0o600).unwrap();
    assert_eq!(fs::read(&victim).unwrap(), b"keep");
    assert!(
        !fs::symlink_metadata(dir.path().join("t"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(dir.path().join("t")).unwrap(), b"NEW");
}

#[test]
fn a_folder_where_the_temporary_goes_or_where_the_target_is_writes_nothing() {
    let (dir, state) = folder();
    fs::create_dir(dir.path().join("t.new")).unwrap();
    assert!(state.write_atomic("t", b"NEW", 0o600).is_err());
    assert!(!dir.path().join("t").exists());
    fs::remove_dir(dir.path().join("t.new")).unwrap();
    fs::create_dir(dir.path().join("u")).unwrap();
    assert!(state.write_atomic("u", b"NEW", 0o600).is_err());
    assert!(dir.path().join("u").is_dir());
    assert_eq!(names(&dir), ["u"]);
}
