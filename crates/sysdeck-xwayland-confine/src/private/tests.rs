#![allow(clippy::unwrap_used)]

use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use super::*;

/// A folder of the test, removed with it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "sysdeck-xwayland-confine-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o777
}

#[test]
fn the_folder_is_made_closed_to_everyone_else() {
    let scratch = Scratch::new("make");
    let folder = scratch.0.join("own");
    prepare(&scratch.0, &folder).unwrap();
    assert_eq!(mode(&folder), 0o700);
}

#[test]
fn a_folder_that_was_left_is_found_again() {
    let scratch = Scratch::new("again");
    let folder = scratch.0.join("own");
    prepare(&scratch.0, &folder).unwrap();
    fs::write(folder.join("kept"), b"x").unwrap();
    prepare(&scratch.0, &folder).unwrap();
    assert!(folder.join("kept").exists());
}

#[test]
fn a_link_in_its_place_is_refused_and_not_followed() {
    let scratch = Scratch::new("link");
    let elsewhere = scratch.0.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::set_permissions(&elsewhere, Permissions::from_mode(0o700)).unwrap();
    let folder = scratch.0.join("own");
    symlink(&elsewhere, &folder).unwrap();
    let error = prepare(&scratch.0, &folder).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert!(error.to_string().contains("not a folder"));
}

#[test]
fn a_file_in_its_place_is_refused() {
    let scratch = Scratch::new("file");
    let folder = scratch.0.join("own");
    fs::write(&folder, b"x").unwrap();
    assert!(
        prepare(&scratch.0, &folder)
            .unwrap_err()
            .to_string()
            .contains("not a folder")
    );
}

#[test]
fn a_folder_that_others_can_reach_is_refused() {
    for open in [0o750, 0o705, 0o755, 0o777] {
        let scratch = Scratch::new("open");
        let folder = scratch.0.join("own");
        fs::create_dir(&folder).unwrap();
        fs::set_permissions(&folder, Permissions::from_mode(open)).unwrap();
        let error = prepare(&scratch.0, &folder).unwrap_err();
        assert!(error.to_string().contains("reached by others"), "{open:o}");
    }
}

#[test]
fn a_folder_of_another_user_is_refused() {
    // The runtime directory of the test is taken to be the root's, so the folder (ours) is not
    // that user's. Root itself owns both, and the case does not arise.
    if fs::metadata("/proc/self").unwrap().uid() == 0 {
        return;
    }
    let scratch = Scratch::new("owner");
    let folder = scratch.0.join("own");
    let error = prepare(Path::new("/"), &folder).unwrap_err();
    assert!(error.to_string().contains("not the user's"));
}

#[test]
fn a_runtime_directory_that_is_not_there_is_an_error() {
    let scratch = Scratch::new("gone");
    let parent = scratch.0.join("gone");
    assert!(prepare(&parent, &parent.join("own")).is_err());
}
