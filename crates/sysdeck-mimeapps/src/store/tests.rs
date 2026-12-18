use std::os::unix::fs::{MetadataExt, symlink};

use super::*;
use crate::limits::MAX_LINE;
use crate::mimeapps::Section;
use crate::testdir::{TestDir, comments};

fn dirs_in(dir: &TestDir) -> Dirs {
    Dirs {
        config_home: dir.path().join("config"),
        config_dirs: vec![],
        data_home: dir.path().join("data"),
        data_dirs: vec![],
    }
}

fn with_default(apps: &MimeApps, id: &str) -> MimeApps {
    let mut out = apps.clone();
    out.set_list(Section::Default, "a/b", &[id.to_owned()])
        .unwrap();
    out
}

#[test]
fn a_missing_file_is_empty_and_the_save_makes_the_folder_and_the_file() {
    let dir = TestDir::new();
    let dirs = dirs_in(&dir);
    let loaded = load_user(&dirs).unwrap();
    assert_eq!(loaded, MimeApps::default());
    let new = with_default(&loaded, "x.desktop");
    save_user(&dirs, &loaded, &new).unwrap();
    assert_eq!(load_user(&dirs).unwrap(), new);
    let file = fs::metadata(dirs.user_file()).unwrap();
    assert_eq!(file.mode() & 0o777, 0o600);
    assert_eq!(
        fs::metadata(&dirs.config_home).unwrap().mode() & 0o777,
        0o700
    );
}

#[test]
fn only_the_one_file_is_left_in_the_folder() {
    let dir = TestDir::new();
    let dirs = dirs_in(&dir);
    let loaded = load_user(&dirs).unwrap();
    save_user(&dirs, &loaded, &with_default(&loaded, "x.desktop")).unwrap();
    let names: Vec<_> = fs::read_dir(&dirs.config_home)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["mimeapps.list"]);
}

#[test]
fn a_changed_file_is_refused_and_left_alone() {
    let dir = TestDir::new();
    let dirs = dirs_in(&dir);
    dir.write(
        "config/mimeapps.list",
        "[Default Applications]\na/b=one.desktop;\n",
    );
    let loaded = load_user(&dirs).unwrap();
    dir.write(
        "config/mimeapps.list",
        "[Default Applications]\na/b=other.desktop;\n",
    );
    let result = save_user(&dirs, &loaded, &with_default(&loaded, "x.desktop"));
    assert!(matches!(result, Err(Error::Changed)));
    let text = fs::read_to_string(dirs.user_file()).unwrap();
    assert_eq!(text, "[Default Applications]\na/b=other.desktop;\n");
}

#[test]
fn a_file_that_appeared_meanwhile_is_a_change() {
    let dir = TestDir::new();
    let dirs = dirs_in(&dir);
    let loaded = load_user(&dirs).unwrap();
    dir.write(
        "config/mimeapps.list",
        "[Default Applications]\na/b=one.desktop;\n",
    );
    let result = save_user(&dirs, &loaded, &with_default(&loaded, "x.desktop"));
    assert!(matches!(result, Err(Error::Changed)));
}

#[test]
fn unknown_content_survives_a_save() {
    let dir = TestDir::new();
    let dirs = dirs_in(&dir);
    let text = "# mine\n[Other]\nk=v\n[Default Applications]\nc/d=y.desktop;\n";
    dir.write("config/mimeapps.list", text);
    let loaded = load_user(&dirs).unwrap();
    save_user(&dirs, &loaded, &with_default(&loaded, "x.desktop")).unwrap();
    let after = fs::read_to_string(dirs.user_file()).unwrap();
    assert_eq!(after, format!("{text}a/b=x.desktop;\n"));
}

#[test]
fn a_hostile_file_is_an_error_and_is_not_overwritten() {
    let dir = TestDir::new();
    let dirs = dirs_in(&dir);
    dir.write_bytes("config/mimeapps.list", b"[Default Applications]\0\n");
    assert!(matches!(load_user(&dirs), Err(Error::Malformed)));
    let empty = MimeApps::default();
    assert!(save_user(&dirs, &empty, &with_default(&empty, "x.desktop")).is_err());
    assert_eq!(
        fs::read(dirs.user_file()).unwrap(),
        b"[Default Applications]\0\n"
    );
}

#[test]
fn too_big_to_write_is_refused() {
    let dir = TestDir::new();
    let dirs = dirs_in(&dir);
    let id = format!("{}.desktop", "a".repeat(192));
    let ids = vec![id; 255];
    let mut big = MimeApps::default();
    for n in 0..21 {
        big.set_list(Section::Added, &format!("a/b{n}"), &ids)
            .unwrap();
    }
    let result = save_user(&dirs, &MimeApps::default(), &big);
    assert!(matches!(result, Err(Error::TooBig)));
    assert!(!dirs.user_file().exists());
}

#[test]
fn the_size_bound_of_a_save_is_exact() {
    let dir = TestDir::new();
    let dirs = dirs_in(&dir);
    let empty = MimeApps::default();
    let exact = MimeApps::parse(&comments(MAX_FILE - 1, MAX_LINE - 1)).unwrap();
    assert_eq!(exact.to_text().len(), MAX_FILE);
    save_user(&dirs, &empty, &exact).unwrap();
    let over = MimeApps::parse(&comments(MAX_FILE, MAX_LINE - 1)).unwrap();
    assert_eq!(over.to_text().len(), MAX_FILE + 1);
    let result = save_user(&dirs, &exact, &over);
    assert!(matches!(result, Err(Error::TooBig)));
}

#[test]
fn a_symlink_is_replaced_not_followed() {
    let dir = TestDir::new();
    let dirs = dirs_in(&dir);
    let target = dir.write(
        "store/real.list",
        "[Default Applications]\na/b=one.desktop;\n",
    );
    fs::create_dir_all(&dirs.config_home).unwrap();
    symlink(&target, dirs.user_file()).unwrap();
    let loaded = load_user(&dirs).unwrap();
    save_user(&dirs, &loaded, &with_default(&loaded, "x.desktop")).unwrap();
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "[Default Applications]\na/b=one.desktop;\n"
    );
    assert!(!fs::symlink_metadata(dirs.user_file()).unwrap().is_symlink());
}
