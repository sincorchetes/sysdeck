//! Where the door is made, and in which folders it is not.

use std::os::unix::fs::PermissionsExt;

use sysdeck_testutil::TempDir;

use super::super::{folder, open_in, path_of};
use super::*;

#[test]
fn the_folder_is_the_first_one_systemd_made_or_the_one_under_the_runtime_folder() {
    let runtime = Some(PathBuf::from("/run/user/1000"));
    assert_eq!(
        folder(
            Some("/run/user/1000/sysdeck-keyring:/elsewhere".into()),
            runtime.clone()
        ),
        Some(PathBuf::from("/run/user/1000/sysdeck-keyring"))
    );
    assert_eq!(
        folder(Some("relative".into()), runtime.clone()),
        Some(PathBuf::from("/run/user/1000/sysdeck-keyring")),
        "a relative one is not one"
    );
    assert_eq!(
        folder(None, runtime),
        Some(PathBuf::from("/run/user/1000/sysdeck-keyring"))
    );
    assert_eq!(folder(None, None), None);
}

#[test]
fn the_door_is_made_in_a_folder_of_this_user_alone_and_said_where() {
    let runtime = TempDir::for_sockets("kd-place");
    let folder = runtime.path().join(place::FOLDER);
    let listener = open_in(&folder).unwrap();
    let mode = fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    assert_eq!(path_of(&listener), Some(folder.join(place::SOCKET)));
}

#[test]
fn a_door_left_by_a_service_that_is_gone_is_made_again() {
    let runtime = TempDir::for_sockets("kd-stale");
    let folder = runtime.path().join(place::FOLDER);
    drop(open_in(&folder).unwrap());
    assert!(folder.join(place::SOCKET).exists(), "left behind");
    let again = open_in(&folder).unwrap();
    assert_eq!(path_of(&again), Some(folder.join(place::SOCKET)));
}

#[test]
fn a_folder_that_others_may_enter_is_not_one_to_listen_in() {
    let runtime = TempDir::for_sockets("kd-open");
    let folder = runtime.path().join(place::FOLDER);
    fs::create_dir(&folder).unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o750)).unwrap();
    let refused = open_in(&folder).unwrap_err();
    assert!(refused.to_string().contains("alone"), "{refused}");
    assert!(!folder.join(place::SOCKET).exists());
}
