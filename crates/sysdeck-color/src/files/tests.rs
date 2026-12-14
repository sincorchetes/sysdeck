use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;
use crate::wish::Profile;

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "sysdeck-color-files-{}-{number}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wished() -> Wish {
    let mut wish = Wish::default();
    wish.night.enabled = true;
    wish.profiles.push(Profile {
        monitor: "DP-1".into(),
        path: "/a.icc".into(),
    });
    wish
}

#[test]
fn a_file_that_is_not_there_wants_nothing() {
    let folder = Folder::new();
    assert_eq!(read(&folder.0.join("color")).unwrap(), Wish::default());
}

#[test]
fn it_is_written_for_the_user_alone_and_read_back() {
    let folder = Folder::new();
    let path = folder.0.join("deep/er/color");
    write(&path, &wished()).unwrap();
    assert_eq!(read(&path).unwrap(), wished());
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let parent = path.parent().unwrap();
    assert_eq!(
        fs::metadata(parent).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let left: Vec<_> = fs::read_dir(parent).unwrap().collect();
    assert_eq!(left.len(), 1, "no file of its own is left behind");
}

#[test]
fn what_is_written_again_replaces_it() {
    let folder = Folder::new();
    let path = folder.0.join("color");
    write(&path, &wished()).unwrap();
    write(&path, &Wish::default()).unwrap();
    assert_eq!(read(&path).unwrap(), Wish::default());
}

#[test]
fn a_big_file_or_a_folder_is_not_read() {
    let folder = Folder::new();
    let path = folder.0.join("color");
    // The limit is 64 KiB: written out, so a change of the constant is seen.
    fs::write(&path, "#".repeat(64 * 1024)).unwrap();
    assert!(read(&path).is_ok());
    fs::write(&path, "#".repeat(64 * 1024 + 1)).unwrap();
    assert!(read(&path).is_err());
    assert!(read(&folder.0).is_err());
    assert!(read_bounded(&path, 64 * 1024).is_err());
    assert_eq!(
        read_bounded(&path, 64 * 1024 + 1).unwrap().len(),
        64 * 1024 + 1
    );
}

#[test]
fn a_failed_write_leaves_no_file_of_its_own() {
    let folder = Folder::new();
    // The place of the file is a folder: the rename fails.
    let path = folder.0.join("color");
    fs::create_dir(&path).unwrap();
    assert!(write(&path, &wished()).is_err());
    let names: Vec<_> = fs::read_dir(&folder.0).unwrap().collect();
    assert_eq!(names.len(), 1);
}

#[test]
fn the_file_is_in_the_configuration_of_the_user() {
    let at = |config: Option<&str>, home: Option<&str>| {
        in_environment(config.map(Into::into), home.map(Into::into))
    };
    let expected = |path: &str| Some(PathBuf::from(path));
    assert_eq!(at(Some("/c"), Some("/h")), expected("/c/sysdeck/color"));
    assert_eq!(at(None, Some("/h")), expected("/h/.config/sysdeck/color"));
    // What is not an absolute path is not taken, and then there is nowhere to write.
    assert_eq!(
        at(Some("c"), Some("/h")),
        expected("/h/.config/sysdeck/color")
    );
    assert_eq!(at(Some("c"), Some("h")), None);
    assert_eq!(at(None, None), None);
}

#[test]
fn the_one_of_this_session_is_the_one_of_its_variables() {
    let variable = |name| std::env::var_os(name);
    assert_eq!(
        config_file(),
        in_environment(variable("XDG_CONFIG_HOME"), variable("HOME"))
    );
    // Where there is a home, there is a file; the tests run in one.
    if variable("HOME").is_some_and(|home| std::path::Path::new(&home).is_absolute()) {
        assert!(config_file().is_some());
    }
}
