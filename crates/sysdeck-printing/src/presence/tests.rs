use std::{os::unix::net::UnixListener, path::PathBuf};

use super::*;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sysdeck-presence-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn nothing_on_disk_means_not_installed() {
    let dir = folder("none");
    assert!(!Presence::new(dir.join("cups.sock"), vec![dir.clone()]).installed());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_socket_means_installed_even_if_nobody_listens() {
    let dir = folder("socket");
    let socket = dir.join("cups.sock");
    drop(UnixListener::bind(&socket).unwrap());
    assert!(Presence::new(socket, vec![]).installed());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_cupsd_file_in_one_of_the_places_means_installed() {
    let dir = folder("binary");
    let empty = folder("binary-empty");
    fs::write(dir.join("cupsd"), b"").unwrap();
    let presence = Presence::new(dir.join("cups.sock"), vec![empty.clone(), dir.clone()]);
    assert!(presence.installed());
    fs::remove_dir_all(dir).unwrap();
    fs::remove_dir_all(empty).unwrap();
}

#[test]
fn a_folder_called_cupsd_is_not_the_daemon() {
    let dir = folder("folder");
    fs::create_dir(dir.join("cupsd")).unwrap();
    assert!(!Presence::new(dir.join("cups.sock"), vec![dir.clone()]).installed());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_standard_places_include_the_path_and_the_real_socket() {
    let presence = Presence::standard();
    assert_eq!(presence.socket, PathBuf::from(CUPS_SOCKET));
    assert!(presence.dirs.contains(&PathBuf::from("/usr/sbin")));
    assert!(presence.dirs.len() >= DIRS.len());
}
