use std::fs;

use super::*;

fn tree(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sysdeck-dns-links-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, name: &str, index: &str) {
    let dir = root.join("sys/class/net").join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("ifindex"), index).unwrap();
}

#[test]
fn the_interfaces_come_by_number() {
    let root = tree("ok");
    put(&root, "wlan0", "3\n");
    put(&root, "lo", "1\n");
    put(&root, "enp5s0", "2\n");
    assert_eq!(
        names(&root),
        [(1, "lo".into()), (2, "enp5s0".into()), (3, "wlan0".into())]
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn what_is_not_an_interface_is_left_out() {
    let root = tree("odd");
    put(&root, "ok0", "5\n");
    put(&root, "bad name", "6\n");
    put(&root, "way-too-long-name-for-linux", "7\n");
    put(&root, "nonum", "x\n");
    fs::create_dir_all(root.join("sys/class/net/noindex")).unwrap();
    assert_eq!(names(&root), [(5, "ok0".into())]);
    assert!(names(&root.join("nowhere")).is_empty());
    let _ = fs::remove_dir_all(root);
}
