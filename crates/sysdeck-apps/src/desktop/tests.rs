use std::{fs, os::unix::fs::PermissionsExt};

use super::*;

#[test]
fn desktop_parser_respects_sections_localization_hidden_flags_and_precedence() {
    let dir1 = std::env::temp_dir().join(format!("sysdeck-apps-d1-{}", std::process::id()));
    let dir2 = std::env::temp_dir().join(format!("sysdeck-apps-d2-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir1);
    let _ = fs::remove_dir_all(&dir2);
    fs::create_dir_all(&dir1).unwrap();
    fs::create_dir_all(&dir2).unwrap();

    // User dir overrides system dir for same desktop ID, and `[Desktop Action]` is ignored!
    fs::write(
        dir1.join("firefox.desktop"),
        "[Desktop Entry]\nType=Application\nName=Firefox\nName[es]=Navegador Firefox\nComment=Web\nExec=firefox --private-window %u\nCategories=Network;WebBrowser;\n\n[Desktop Action new]\nExec=evil-override\n",
    )
    .unwrap();
    fs::write(
        dir2.join("firefox.desktop"),
        "[Desktop Entry]\nType=Application\nName=Old Firefox\nExec=firefox\n",
    )
    .unwrap();
    fs::write(
        dir2.join("hidden.desktop"),
        "[Desktop Entry]\nType=Application\nName=Secret\nNoDisplay=true\nExec=secret\n",
    )
    .unwrap();

    let apps = scan_dirs(&[dir1.clone(), dir2.clone()], "es-ES");
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].name, "Navegador Firefox");
    assert_eq!(apps[0].program, "firefox");
    assert_eq!(apps[0].args, ["--private-window"]);

    let _ = fs::remove_dir_all(&dir1);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn executable_resolver_finds_valid_binary_and_rejects_world_writable() {
    let dir = std::env::temp_dir().join(format!("sysdeck-apps-bin-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let good = dir.join("my-gui");
    fs::write(&good, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&good, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        resolve_executable("my-gui", std::slice::from_ref(&dir)).unwrap(),
        good.to_str().unwrap()
    );

    let bad = dir.join("writable-gui");
    fs::write(&bad, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&bad, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(
        resolve_executable("writable-gui", std::slice::from_ref(&dir))
            .unwrap_err()
            .contains("world-writable")
    );

    let _ = fs::remove_dir_all(&dir);
}
