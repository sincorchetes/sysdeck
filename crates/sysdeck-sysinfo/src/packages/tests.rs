use std::{fs, os::unix::fs::symlink, path::PathBuf};

use rusqlite::Connection;

use super::*;

struct Tree(PathBuf);

impl Tree {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("sysdeck-packages-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn put(&self, path: &str, text: &str) {
        let full = self.0.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }

    fn folder(&self, path: &str) {
        fs::create_dir_all(self.0.join(path)).unwrap();
    }

    fn link(&self, path: &str, target: &str) {
        let full = self.0.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        symlink(target, full).unwrap();
    }

    /// A store of Nix: `a` needs `b` and `c`, `b` needs `c`, and `z` is something else.
    fn nix_store(&self) {
        let path = self.0.join("nix/var/nix/db/db.sqlite");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let db = Connection::open(path).unwrap();
        db.execute_batch(
            "CREATE TABLE ValidPaths (id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL);
             CREATE TABLE Refs (referrer INTEGER NOT NULL, reference INTEGER NOT NULL);
             INSERT INTO ValidPaths VALUES (1, '/nix/store/aaa-system'), (2, '/nix/store/bbb-bash'),
                (3, '/nix/store/ccc-glibc'), (4, '/nix/store/zzz-other'), (5, '/nix/store/uuu-profile');
             INSERT INTO Refs VALUES (1, 2), (1, 3), (2, 3), (2, 2), (4, 3), (5, 3);",
        )
        .unwrap();
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn of(counts: &[Count], manager: Manager) -> Option<usize> {
    counts
        .iter()
        .find(|c| c.manager == manager)
        .map(|c| c.count)
}

#[test]
fn a_machine_with_no_manager_has_no_count() {
    let tree = Tree::new("none");
    assert!(count(&tree.0, Some(&tree.0.join("home"))).is_empty());
}

#[test]
fn dpkg_counts_what_is_installed_and_not_what_is_only_configured_or_gone() {
    let tree = Tree::new("dpkg");
    tree.put(
        "var/lib/dpkg/status",
        "Package: a\nStatus: install ok installed\nVersion: 1\n\n\
         Package: b\nStatus: install ok installed\n\n\
         Package: c\nStatus: deinstall ok config-files\n\n\
         Package: d\nStatus: purge ok not-installed\n\n\
         Package: e\nStatus: hold ok installed\n\n\
         Package: f\nDescription: Status: install ok installed (not a field)\n",
    );
    assert_eq!(of(&count(&tree.0, None), Manager::Dpkg), Some(3));
}

#[test]
fn apk_counts_one_line_per_package() {
    let tree = Tree::new("apk");
    tree.put(
        "lib/apk/db/installed",
        "C:Q1x\nP:musl\nV:1\n\nC:Q1y\nP:busybox\nV:2\n\nC:Q1z\nP:zlib\n",
    );
    assert_eq!(of(&count(&tree.0, None), Manager::Apk), Some(3));
}

#[test]
fn pacman_counts_a_folder_per_package_and_not_the_files_beside_them() {
    let tree = Tree::new("pacman");
    tree.folder("var/lib/pacman/local/bash-5.2-1");
    tree.folder("var/lib/pacman/local/glibc-2.40-1");
    tree.put("var/lib/pacman/local/ALPM_DB_VERSION", "9\n");
    assert_eq!(of(&count(&tree.0, None), Manager::Pacman), Some(2));
}

#[test]
fn flatpak_counts_the_applications_of_the_system_and_of_the_user_apart() {
    let tree = Tree::new("flatpak");
    tree.folder("var/lib/flatpak/app/org.gnome.Calculator");
    tree.folder("home/.local/share/flatpak/app/org.mozilla.firefox");
    tree.folder("home/.local/share/flatpak/app/org.videolan.VLC");
    let counts = count(&tree.0, Some(&tree.0.join("home")));
    assert_eq!(of(&counts, Manager::FlatpakSystem), Some(1));
    assert_eq!(of(&counts, Manager::FlatpakUser), Some(2));
}

#[test]
fn nix_counts_the_closure_of_the_system_once_each_and_nothing_else() {
    let tree = Tree::new("nix");
    tree.nix_store();
    tree.link("run/current-system", "/nix/store/aaa-system");
    assert_eq!(of(&count(&tree.0, None), Manager::NixSystem), Some(3));
}

#[test]
fn nix_follows_the_links_of_a_profile_to_its_store_path() {
    let tree = Tree::new("profile");
    tree.nix_store();
    // `~/.nix-profile` -> the profile of the user -> a generation -> the store.
    tree.link(
        "home/.nix-profile",
        "/nix/var/nix/profiles/per-user/u/profile",
    );
    tree.link("nix/var/nix/profiles/per-user/u/profile", "profile-3-link");
    tree.link(
        "nix/var/nix/profiles/per-user/u/profile-3-link",
        "/nix/store/uuu-profile",
    );
    let counts = count(&tree.0, Some(&tree.0.join("home")));
    assert_eq!(of(&counts, Manager::NixUser), Some(2));
}

#[test]
fn a_link_that_never_reaches_the_store_or_a_path_that_is_not_in_the_database_has_no_count() {
    let tree = Tree::new("nolink");
    tree.nix_store();
    tree.link("run/current-system", "/somewhere/else");
    assert_eq!(of(&count(&tree.0, None), Manager::NixSystem), None);
    tree.link("home/.nix-profile", "/nix/store/not-in-the-database");
    assert_eq!(
        of(
            &count(&tree.0, Some(&tree.0.join("home"))),
            Manager::NixUser
        ),
        None
    );
    // A loop of links is given up on.
    tree.link("loop/a", "/loop/b");
    tree.link("loop/b", "/loop/a");
    assert_eq!(sqlite::nix(&tree.0, Path::new("loop/a")), None);
}

#[test]
fn rpm_counts_the_rows_in_the_place_it_keeps_them_now_or_the_old_one() {
    for place in [
        "usr/lib/sysimage/rpm/rpmdb.sqlite",
        "var/lib/rpm/rpmdb.sqlite",
    ] {
        let tree = Tree::new("rpm");
        let path = tree.0.join(place);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let db = Connection::open(path).unwrap();
        db.execute_batch("CREATE TABLE Packages (hnum INTEGER PRIMARY KEY, blob BLOB); INSERT INTO Packages (blob) VALUES (x'00'), (x'01'), (x'02'), (x'03');")
            .unwrap();
        drop(db);
        assert_eq!(of(&count(&tree.0, None), Manager::Rpm), Some(4), "{place}");
    }
}

#[test]
fn a_file_that_is_not_a_database_or_not_a_regular_file_has_no_count() {
    let tree = Tree::new("hostile");
    tree.put("usr/lib/sysimage/rpm/rpmdb.sqlite", "this is not sqlite");
    tree.put("nix/var/nix/db/db.sqlite", "neither is this");
    tree.link("run/current-system", "/nix/store/aaa-system");
    fs::create_dir_all(tree.0.join("var/lib/dpkg/status")).unwrap();
    let counts = count(&tree.0, None);
    assert_eq!(of(&counts, Manager::Rpm), None);
    assert_eq!(of(&counts, Manager::NixSystem), None);
    assert_eq!(of(&counts, Manager::Dpkg), None);
}

#[test]
fn a_root_whose_name_means_something_to_a_uri_is_refused() {
    let root = std::env::temp_dir().join(format!("sysdeck-pk#odd?name-{}", std::process::id()));
    fs::create_dir_all(root.join("nix/var/nix/db")).unwrap();
    fs::write(root.join("nix/var/nix/db/db.sqlite"), "").unwrap();
    assert!(sqlite::nix(&root, Path::new("run/current-system")).is_none());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_managers_have_names_that_are_plain() {
    for m in [
        Manager::NixSystem,
        Manager::NixUser,
        Manager::Dpkg,
        Manager::Pacman,
        Manager::Apk,
        Manager::Rpm,
        Manager::FlatpakSystem,
        Manager::FlatpakUser,
    ] {
        assert!(m.name().chars().all(|c| c.is_ascii_lowercase() || c == '-'));
    }
}
