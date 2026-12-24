#![allow(clippy::unwrap_used)]

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use super::*;

const ME: u32 = 1000;

/// A folder of ours for a test, removed with what is in it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let folder = std::env::temp_dir().join(format!(
            "sysdeck-xsockets-safety-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn mine() -> u32 {
    rustix::process::geteuid().as_raw()
}

#[test]
fn a_folder_of_root_or_of_the_user_that_is_sticky_when_open_is_right() {
    for (owner, mode) in [
        (0, 0o1777),
        (ME, 0o1777),
        (0, 0o755),
        (ME, 0o700),
        (0, 0o1775),
    ] {
        assert_eq!(
            directory_problem(false, true, owner, mode, ME),
            None,
            "{owner} {mode:o}"
        );
    }
}

#[test]
fn a_link_is_not_a_folder_to_use_whatever_it_points_to() {
    assert_eq!(
        directory_problem(true, true, 0, 0o1777, ME),
        Some("is a link")
    );
    assert_eq!(
        directory_problem(true, false, 0, 0o777, ME),
        Some("is a link")
    );
}

#[test]
fn what_is_not_a_folder_is_refused() {
    assert_eq!(
        directory_problem(false, false, 0, 0o1777, ME),
        Some("is not a folder")
    );
}

#[test]
fn a_folder_of_another_user_is_refused_even_if_it_is_sticky() {
    assert_eq!(
        directory_problem(false, true, ME.wrapping_add(1), 0o1777, ME),
        Some("belongs to another user")
    );
}

#[test]
fn a_folder_that_anybody_can_write_in_needs_the_sticky_bit() {
    let open = Some("can be written by anybody and is not sticky");
    assert_eq!(directory_problem(false, true, 0, 0o777, ME), open);
    assert_eq!(directory_problem(false, true, ME, 0o770, ME), open);
    assert_eq!(directory_problem(false, true, ME, 0o707, ME), open);
    assert_eq!(directory_problem(false, true, ME, 0o1770, ME), None);
}

#[test]
fn a_real_folder_of_the_user_that_is_closed_to_others_passes() {
    let scratch = Scratch::new("closed");
    fs::set_permissions(&scratch.0, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(check_directory(&scratch.0, mine()).is_ok());
}

#[test]
fn a_real_folder_open_to_all_with_no_sticky_bit_is_refused_with_its_path() {
    let scratch = Scratch::new("open");
    fs::set_permissions(&scratch.0, fs::Permissions::from_mode(0o777)).unwrap();
    let error = check_directory(&scratch.0, mine()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    let said = error.to_string();
    assert!(
        said.contains(scratch.0.to_str().unwrap()) && said.contains("not sticky"),
        "{said}"
    );
}

#[test]
fn a_link_to_a_good_folder_is_still_refused() {
    let scratch = Scratch::new("link");
    let real = scratch.0.join("real");
    fs::create_dir(&real).unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o700)).unwrap();
    let link = scratch.0.join("link");
    symlink(&real, &link).unwrap();
    let error = check_directory(&link, mine()).unwrap_err();
    assert!(error.to_string().contains("is a link"), "{error}");
}

#[test]
fn a_folder_that_is_not_there_is_made_as_tmpfiles_makes_it_and_a_file_in_its_place_is_refused() {
    let scratch = Scratch::new("make");
    let folder = scratch.0.join(".X11-unix");
    ensure_directory(&folder, mine()).unwrap();
    assert_eq!(
        fs::metadata(&folder).unwrap().permissions().mode() & 0o7777,
        SHARED
    );
    // The second time it is the same folder, looked at and not remade.
    ensure_directory(&folder, mine()).unwrap();

    let file = scratch.0.join("file");
    fs::write(&file, "").unwrap();
    assert!(ensure_directory(&file, mine()).is_err());
    assert!(ensure_directory(&scratch.0.join("no/such/parent"), mine()).is_err());
}

#[test]
fn a_lock_of_the_user_holds_the_number_of_a_process() {
    let scratch = Scratch::new("lock");
    let lock = scratch.0.join("lock");
    fs::write(&lock, "      1234\n").unwrap();
    assert_eq!(read_lock(&lock, mine()), Lock::Held(1234));
}

#[test]
fn a_lock_that_is_not_there_is_missing() {
    let scratch = Scratch::new("none");
    assert_eq!(read_lock(&scratch.0.join("lock"), mine()), Lock::Missing);
}

#[test]
fn a_lock_that_is_a_link_or_a_folder_or_of_another_user_is_foreign() {
    let scratch = Scratch::new("foreign");
    let target = scratch.0.join("target");
    fs::write(&target, "1234\n").unwrap();
    let link = scratch.0.join("link");
    symlink(&target, &link).unwrap();
    assert_eq!(read_lock(&link, mine()), Lock::Foreign);
    assert_eq!(read_lock(&scratch.0, mine()), Lock::Foreign);
    // A file that the user did not make: the user is not the one it is checked for.
    assert_eq!(read_lock(&target, mine().wrapping_add(1)), Lock::Foreign);
}

#[test]
fn a_lock_that_says_no_number_or_is_too_long_is_garbled() {
    let scratch = Scratch::new("garbled");
    for (name, text) in [
        ("words", "not a number".to_owned()),
        ("empty", String::new()),
        ("negative", "-5".to_owned()),
        ("long", "1".repeat(200)),
    ] {
        let lock = scratch.0.join(name);
        fs::write(&lock, text).unwrap();
        assert_eq!(read_lock(&lock, mine()), Lock::Garbled, "{name}");
    }
}

#[test]
fn the_same_file_is_the_same_and_two_files_of_one_device_are_not() {
    let scratch = Scratch::new("same");
    let one = scratch.0.join("one");
    let two = scratch.0.join("two");
    fs::write(&one, "1").unwrap();
    fs::write(&two, "1").unwrap();
    let (a, b) = (fs::metadata(&one).unwrap(), fs::metadata(&two).unwrap());
    assert!(is_same_file(&a, &fs::metadata(&one).unwrap()));
    assert!(!is_same_file(&a, &b));
}

#[test]
fn a_path_below_a_file_is_an_error_of_its_own_and_nothing_is_made() {
    let scratch = Scratch::new("below");
    let file = scratch.0.join("file");
    fs::write(&file, "").unwrap();
    let error = ensure_directory(&file.join("sub"), mine()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotADirectory);
    assert!(!file.join("sub").exists());
}
