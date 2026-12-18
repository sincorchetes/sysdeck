use std::{
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::PathBuf,
};

use super::*;

const KEY: &[u8] = include_bytes!("../../../sysdeck-core/src/repository/testdata/one.asc");

struct Tree(PathBuf);

impl Tree {
    fn new(label: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("sysdeck-repod-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in ["etc/yum.repos.d", "etc/pki/rpm-gpg"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join("etc/os-release"), "ID=fedora\n").unwrap();
        Self(root)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn acme() -> Repository {
    Repository::new(Family::Dnf, "acme", "https://e.org/r", "", &[], true).unwrap()
}

#[test]
fn a_repository_is_written_with_its_key_and_nothing_else_is_left() {
    let tree = Tree::new("add");
    let disk = Disk::under(&tree.0);
    assert_eq!(disk.family(), Some(Family::Dnf));
    let key = Key::read(KEY).unwrap();
    disk.add(&acme(), &key).unwrap();
    let file = tree.0.join("etc/yum.repos.d/sysdeck-acme.repo");
    assert_eq!(fs::read_to_string(&file).unwrap(), acme().file());
    assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o644);
    let keys: Vec<_> = fs::read_dir(tree.0.join("etc/pki/rpm-gpg"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(keys, ["sysdeck-acme.asc"], "no draft is left");
}

#[test]
fn nothing_that_exists_is_replaced() {
    let tree = Tree::new("exists");
    let disk = Disk::under(&tree.0);
    let key = Key::read(KEY).unwrap();
    for taken in [
        "etc/yum.repos.d/sysdeck-acme.repo",
        "etc/pki/rpm-gpg/sysdeck-acme.asc",
    ] {
        fs::write(tree.0.join(taken), "mine").unwrap();
        let error = disk.add(&acme(), &key).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{taken}");
        assert_eq!(fs::read_to_string(tree.0.join(taken)).unwrap(), "mine");
        fs::remove_file(tree.0.join(taken)).unwrap();
        assert!(!tree.0.join("etc/yum.repos.d/sysdeck-acme.repo").exists());
        assert!(!tree.0.join("etc/pki/rpm-gpg/sysdeck-acme.asc").exists());
    }
}

#[test]
fn removing_takes_both_files_and_says_when_there_is_nothing() {
    let tree = Tree::new("remove");
    let disk = Disk::under(&tree.0);
    let key = Key::read(KEY).unwrap();
    disk.add(&acme(), &key).unwrap();
    disk.remove(Family::Dnf, &acme().name).unwrap();
    assert!(!tree.0.join("etc/pki/rpm-gpg/sysdeck-acme.asc").exists());
    let error = disk.remove(Family::Dnf, &acme().name).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}

#[test]
fn of_many_adds_of_one_name_exactly_one_wins_and_its_files_are_whole() {
    let tree = Tree::new("race");
    let disk = Disk::under(&tree.0);
    let key = Key::read(KEY).unwrap();
    let won = std::thread::scope(|scope| {
        let all: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| disk.add(&acme(), &key).is_ok()))
            .collect();
        all.into_iter()
            .filter_map(|t| t.join().ok())
            .filter(|ok| *ok)
            .count()
    });
    assert_eq!(won, 1);
    let written = fs::read_to_string(tree.0.join("etc/pki/rpm-gpg/sysdeck-acme.asc")).unwrap();
    assert_eq!(written, key.armored());
}

#[test]
fn a_file_that_changed_after_the_change_was_planned_is_not_written_over() {
    let planned = "[a]\nname=A\n";
    for now in [
        "[a]\nname=Other\n",
        "[a]\nname=A\n[b]\nname=B\n",
        "[a]\nname=",
    ] {
        let tree = Tree::new("changed");
        let disk = Disk::under(&tree.0);
        let file = tree.0.join("etc/yum.repos.d/one.repo");
        fs::write(&file, now).unwrap();
        let refused = disk.save(&file, planned, "[a]\nname=Mine\n").unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::ResourceBusy, "{now:?}");
        assert_eq!(fs::read_to_string(&file).unwrap(), now);
        assert!(!tree.0.join("var/lib/sysdeck-repo").exists());
    }
}

#[test]
fn putting_back_a_file_replaces_all_of_it_and_never_follows_a_link() {
    let tree = Tree::new("putback");
    let file = tree.0.join("etc/yum.repos.d/one.repo");
    fs::write(&file, "something that is long").unwrap();
    overwrite(&file, "short").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "short");
    let link = tree.0.join("etc/yum.repos.d/link.repo");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert!(overwrite(&link, "x").is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "short");
}

#[test]
fn a_file_that_is_still_as_planned_is_written_whole_even_when_the_new_text_is_shorter() {
    let tree = Tree::new("shorter");
    let disk = Disk::under(&tree.0);
    let file = tree.0.join("etc/yum.repos.d/one.repo");
    fs::write(&file, "[a]\nname=A very long name\n").unwrap();
    disk.save(&file, "[a]\nname=A very long name\n", "[a]\n")
        .unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "[a]\n");
}

#[test]
fn editing_changes_one_section_in_place_and_keeps_a_copy_of_what_was() {
    let tree = Tree::new("edit");
    let disk = Disk::under(&tree.0);
    let file = tree.0.join("etc/yum.repos.d/two.repo");
    let old = "[a]\nname=A\nbaseurl=https://a/\n[b]\nname=B\n";
    fs::write(&file, old).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o664)).unwrap();
    let before = file.metadata().unwrap().ino();
    let changes = Changes(vec![("name".into(), "Mine".into())]);
    assert!(disk.has("a") && !disk.has("c"));
    disk.edit("a", &changes).unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        old.replace("name=A", "name=Mine")
    );
    let after = file.metadata().unwrap();
    assert_eq!((after.ino(), after.mode() & 0o777), (before, 0o664));
    assert_eq!(
        fs::read_to_string(tree.0.join("var/lib/sysdeck-repo/two.repo.before")).unwrap(),
        old
    );
    let missing = disk.edit("c", &changes).unwrap_err();
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
}
