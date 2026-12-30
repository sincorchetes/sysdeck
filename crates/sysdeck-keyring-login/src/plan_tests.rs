//! What the plan of the helper says: where the keyring is, and where the bus is.

use std::fs;

use super::*;

#[test]
fn the_keyring_is_a_file_and_not_a_folder_or_a_link() {
    let folder =
        std::env::temp_dir().join(format!("sysdeck-keyring-login-file-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    assert!(!has_keyring(&folder));
    fs::create_dir(folder.join("main.vault")).unwrap();
    assert!(!has_keyring(&folder));
    fs::remove_dir(folder.join("main.vault")).unwrap();
    fs::write(folder.join("real"), b"x").unwrap();
    std::os::unix::fs::symlink(folder.join("real"), folder.join("main.vault")).unwrap();
    assert!(!has_keyring(&folder), "a link is not followed");
    fs::remove_file(folder.join("main.vault")).unwrap();
    fs::write(folder.join("main.vault"), b"x").unwrap();
    assert!(has_keyring(&folder));
    let _ = fs::remove_dir_all(&folder);
}

#[test]
fn the_bus_is_in_the_runtime_folder_when_that_is_named_in_full() {
    assert_eq!(
        address_of(Some("/run/user/1000".into())).as_deref(),
        Some("unix:path=/run/user/1000/bus")
    );
    assert_eq!(address_of(Some("relative".into())), None);
    assert_eq!(address_of(None), None);
}
