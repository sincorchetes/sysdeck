use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use sysdeck_testutil::TempDir;

use super::*;
use crate::testing::daemon;

fn apt() -> Daemon {
    let mut apt = daemon("ubuntu;24.04;x86_64");
    apt.backend = "apt".into();
    apt
}

fn mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn only_a_package_of_this_system_that_nobody_else_can_change() {
    let home = TempDir::new("file");
    let trust = Trust::through(&std::env::temp_dir());
    let file = home.path().join("a.deb");
    fs::write(&file, "x").unwrap();
    mode(&file, 0o644);
    let ask = |typed: &str| check(typed, Some(home.path()), &apt(), &trust).map(|(path, _)| path);
    assert_eq!(ask("~/a.deb"), Ok(file.to_str().unwrap().to_owned()));
    assert_eq!(ask("a.deb"), Err(Problem::Path));
    assert_eq!(ask("~/a.rpm"), Err(Problem::Kind));
    assert_eq!(ask("~/b.deb"), Err(Problem::Missing));
    // A group that no account says is private is anyone's, like everyone.
    for open in [0o664, 0o666] {
        mode(&file, open);
        assert_eq!(ask("~/a.deb"), Err(Problem::Unsafe), "{open:o}");
    }
}

#[test]
fn each_backend_takes_the_files_of_its_system_and_an_unknown_one_none() {
    let home = TempDir::new("file");
    let trust = Trust::through(&std::env::temp_dir());
    let cases = [
        ("dummy", "a.rpm", true),
        ("dnf", "a.rpm", true),
        ("alpm", "a.pkg.tar.zst", true),
        ("aptcc", "a.deb", true),
        ("apt", "a.rpm", false),
        ("unknown", "a.deb", false),
    ];
    for (backend, name, taken) in cases {
        fs::write(home.path().join(name), "x").unwrap();
        let mut daemon = daemon("fedora;40;x86_64");
        daemon.backend = backend.into();
        let typed = home.path().join(name);
        let found = check(typed.to_str().unwrap(), None, &daemon, &trust);
        assert_eq!(found.is_ok(), taken, "{backend} {name}");
    }
}

#[test]
fn a_link_is_refused_even_when_it_leads_to_a_good_file() {
    let home = TempDir::new("file");
    let trust = Trust::through(&std::env::temp_dir());
    fs::write(home.path().join("real.deb"), "x").unwrap();
    std::os::unix::fs::symlink("real.deb", home.path().join("link.deb")).unwrap();
    let typed = home.path().join("link.deb");
    let ask = check(typed.to_str().unwrap(), None, &apt(), &trust);
    assert_eq!(ask.map(|_| ()), Err(Problem::Unsafe));
}

#[test]
fn a_folder_that_is_a_link_is_followed_and_the_real_path_is_pinned() {
    let home = TempDir::new("file");
    let trust = Trust::through(&std::env::temp_dir());
    fs::create_dir(home.path().join("real")).unwrap();
    fs::write(home.path().join("real/a.deb"), "x").unwrap();
    std::os::unix::fs::symlink("real", home.path().join("via")).unwrap();
    let typed = home.path().join("via/a.deb");
    let (path, _) = check(typed.to_str().unwrap(), None, &apt(), &trust).unwrap();
    assert_eq!(
        Path::new(&path),
        fs::canonicalize(home.path().join("real/a.deb")).unwrap()
    );
}

#[test]
fn the_shared_temporary_folder_is_not_a_place_for_a_file_that_root_will_read() {
    let home = TempDir::new("file");
    let file = home.path().join("a.deb");
    fs::write(&file, "x").unwrap();
    let shared = fs::metadata(std::env::temp_dir())
        .unwrap()
        .permissions()
        .mode();
    if shared & 0o022 == 0 {
        return;
    }
    let ask = check(file.to_str().unwrap(), None, &apt(), &Trust::default());
    assert_eq!(ask.map(|_| ()), Err(Problem::Unsafe));
}

#[tokio::test]
async fn the_file_is_looked_at_again_right_before_packagekit_is_asked() {
    let home = TempDir::new("file");
    let file = home.path().join("a.deb");
    fs::write(&file, "package").unwrap();
    let path = file.to_str().unwrap();
    let pin = Pin::take(&file, &Trust::through(&std::env::temp_dir())).unwrap();
    assert!(still_the_same(path, &pin).await.is_ok());
    // Swapped for another after the user chose it: PackageKit is never asked.
    fs::write(&file, "pack4ge").unwrap();
    let refused = still_the_same(path, &pin).await.unwrap_err().to_string();
    assert_eq!(refused, t!("file_changed"));
    fs::remove_file(&file).unwrap();
    let gone = still_the_same(path, &pin).await.unwrap_err().to_string();
    assert_eq!(gone, t!("file_missing"));
}
