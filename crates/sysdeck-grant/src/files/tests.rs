#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

use sysdeck_testutil::TempDir;

use super::*;

fn rig() -> (TempDir, Root) {
    let dir = TempDir::new("grant-files");
    fs::create_dir_all(dir.path().join("etc/sub")).unwrap();
    fs::write(dir.path().join("etc/plain"), b"hello").unwrap();
    let root = Root::open(dir.path()).unwrap();
    (dir, root)
}

fn mode_of(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().mode() & 0o7777
}

#[test]
fn what_is_at_a_path_is_told_without_following_a_link() {
    let (dir, root) = rig();
    fs::set_permissions(
        dir.path().join("etc/plain"),
        PermissionsExt::from_mode(0o640),
    )
    .unwrap();
    symlink("plain", dir.path().join("etc/link")).unwrap();
    symlink("nowhere", dir.path().join("etc/dangling")).unwrap();
    let own = fs::metadata(dir.path()).unwrap();

    let plain = root.meta(Path::new("/etc/plain")).unwrap().unwrap();
    assert_eq!(
        plain,
        Meta {
            uid: own.uid(),
            gid: own.gid(),
            mode: 0o640,
            kind: Kind::File
        }
    );
    let folder = root.meta(Path::new("/etc/sub")).unwrap().unwrap();
    assert_eq!(folder.kind, Kind::Folder);
    assert_eq!(
        root.meta(Path::new("/")).unwrap().unwrap().kind,
        Kind::Folder
    );
    assert_eq!(root.meta(Path::new("/etc/missing")).unwrap(), None);
    assert_eq!(root.meta(Path::new("/none/missing")).unwrap(), None);
    for link in ["/etc/link", "/etc/dangling"] {
        assert_eq!(
            root.meta(Path::new(link)).unwrap().unwrap().kind,
            Kind::Other
        );
    }
}

#[test]
fn a_link_on_the_way_or_at_the_end_is_an_error_and_never_a_way_through() {
    let (dir, root) = rig();
    let outside = TempDir::new("grant-outside");
    fs::write(outside.path().join("secret"), b"s").unwrap();
    symlink(outside.path(), dir.path().join("etc/way")).unwrap();
    symlink(outside.path().join("secret"), dir.path().join("etc/end")).unwrap();

    assert!(is_link(
        &root.meta(Path::new("/etc/way/secret")).unwrap_err()
    ));
    assert!(is_link(
        &root.hold(Path::new("/etc/way/secret")).err().unwrap()
    ));
    assert!(is_link(&root.hold(Path::new("/etc/end")).err().unwrap()));
    assert!(is_link(&root.read(Path::new("/etc/end"), 10).unwrap_err()));
    assert!(is_link(&root.names(Path::new("/etc/way"), 10).unwrap_err()));
    assert!(is_link(
        &root.folder(Path::new("/etc/way"), Some(0o700)).unwrap_err()
    ));
    let written = root.write(Path::new("/etc/way"), "new", b"x", 0o644, None);
    assert!(is_link(&written.unwrap_err()));
    assert!(is_link(
        &root.remove(Path::new("/etc/way"), "secret").unwrap_err()
    ));
    assert!(!outside.path().join("new").exists());
    assert!(outside.path().join("secret").exists());
    assert!(!is_link(&io::Error::from(io::ErrorKind::NotFound)));
}

#[test]
fn nothing_above_the_root_is_reached() {
    let (_dir, root) = rig();
    assert!(root.meta(Path::new("/etc/../../etc/passwd")).is_err());
    assert!(root.hold(Path::new("/..")).is_err());
    let above = root.folder(Path::new("/etc/../.."), None).unwrap_err();
    assert_eq!(above.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn a_plain_file_is_read_up_to_its_bound() {
    let (_dir, root) = rig();
    let (bytes, meta) = root.read(Path::new("/etc/plain"), 5).unwrap();
    assert_eq!((bytes.as_slice(), meta.kind), (&b"hello"[..], Kind::File));
    let long = root.read(Path::new("/etc/plain"), 4).unwrap_err();
    assert_eq!(long.kind(), io::ErrorKind::InvalidData);
    let folder = root.read(Path::new("/etc/sub"), 5).unwrap_err();
    assert_eq!(folder.kind(), io::ErrorKind::InvalidInput);
    let missing = root.read(Path::new("/etc/missing"), 5).unwrap_err();
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
}

#[test]
fn the_names_of_a_folder_are_sorted_and_bounded() {
    let (dir, root) = rig();
    for name in ["b", "a", ".hidden"] {
        fs::write(dir.path().join("etc/sub").join(name), b"").unwrap();
    }
    let names = root.names(Path::new("/etc/sub"), 3).unwrap().unwrap();
    assert_eq!(names, [".", "..", ".hidden", "a", "b"]);
    let many = root.names(Path::new("/etc/sub"), 2).unwrap_err();
    assert_eq!(many.kind(), io::ErrorKind::InvalidData);
    assert_eq!(root.names(Path::new("/etc/none"), 3).unwrap(), None);
    assert!(root.names(Path::new("/etc/plain"), 3).is_err());
}

#[test]
fn a_folder_is_made_part_by_part_only_when_asked() {
    let (dir, root) = rig();
    let missing = root.folder(Path::new("/var/lib/x"), None).unwrap_err();
    assert_eq!(missing.kind(), io::ErrorKind::NotFound);
    assert!(!dir.path().join("var").exists());
    root.folder(Path::new("/var/lib/x"), Some(0o700)).unwrap();
    for made in ["var", "var/lib", "var/lib/x"] {
        assert_eq!(mode_of(&dir.path().join(made)), 0o700, "{made}");
    }
    root.folder(Path::new("/var/lib/x"), Some(0o755)).unwrap();
    assert_eq!(mode_of(&dir.path().join("var/lib/x")), 0o700);
    root.folder(Path::new("/"), None).unwrap();
    assert!(root.folder(Path::new("/etc/plain"), Some(0o700)).is_err());
}

#[test]
fn a_file_is_written_whole_with_its_mode_over_what_was_there() {
    let (dir, root) = rig();
    let at = |name: &str| dir.path().join("etc/new").join(name);
    root.write(Path::new("/etc/new"), "f", b"one", 0o644, Some(0o755))
        .unwrap();
    assert_eq!(fs::read(at("f")).unwrap(), b"one");
    assert_eq!(mode_of(&at("f")), 0o644);
    assert_eq!(mode_of(&dir.path().join("etc/new")), 0o755);

    fs::write(at(".f.tmp"), b"left by a run that was cut").unwrap();
    root.write(Path::new("/etc/new"), "f", b"two", 0o600, None)
        .unwrap();
    assert_eq!(fs::read(at("f")).unwrap(), b"two");
    assert_eq!(mode_of(&at("f")), 0o600);
    assert!(!at(".f.tmp").exists());
    let none = root.write(Path::new("/etc/none"), "f", b"x", 0o600, None);
    assert_eq!(none.unwrap_err().kind(), io::ErrorKind::NotFound);
}

#[test]
fn a_link_with_the_name_of_the_file_is_replaced_and_not_written_through() {
    let (dir, root) = rig();
    let target = dir.path().join("etc/plain");
    symlink(&target, dir.path().join("etc/sub/f")).unwrap();
    symlink(&target, dir.path().join("etc/sub/.f.tmp")).unwrap();
    root.write(Path::new("/etc/sub"), "f", b"new", 0o644, None)
        .unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"hello");
    let written = dir.path().join("etc/sub/f");
    assert!(fs::symlink_metadata(&written).unwrap().is_file());
    assert_eq!(fs::read(&written).unwrap(), b"new");
}

#[test]
fn a_file_is_removed_once() {
    let (dir, root) = rig();
    assert!(root.remove(Path::new("/etc"), "plain").unwrap());
    assert!(!dir.path().join("etc/plain").exists());
    assert!(!root.remove(Path::new("/etc"), "plain").unwrap());
    assert!(!root.remove(Path::new("/etc/none"), "plain").unwrap());
    assert!(root.remove(Path::new("/etc"), "sub").is_err());
}

#[test]
fn what_is_held_is_given_its_owner_group_and_mode() {
    let (dir, root) = rig();
    let path = dir.path().join("etc/plain");
    fs::set_permissions(&path, PermissionsExt::from_mode(0o664)).unwrap();
    let held = root.hold(Path::new("/etc/plain")).unwrap();
    assert_eq!(held.meta.mode, 0o664);
    let (uid, gid) = (held.meta.uid, held.meta.gid);
    held.set(Some(uid), gid, 0o640).unwrap();
    assert_eq!(mode_of(&path), 0o640);
    held.set(None, gid, 0o1644).unwrap();
    assert_eq!(mode_of(&path), 0o1644);
    let after = fs::metadata(&path).unwrap();
    assert_eq!((after.uid(), after.gid()), (uid, gid));

    let folder = root.hold(Path::new("/etc/sub")).unwrap();
    folder.set(None, gid, 0o1775).unwrap();
    assert_eq!(mode_of(&dir.path().join("etc/sub")), 0o1775);
}

#[test]
fn an_owner_that_cannot_be_given_is_an_error_and_the_mode_is_not_widened() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let (dir, root) = rig();
    let path = dir.path().join("etc/plain");
    fs::set_permissions(&path, PermissionsExt::from_mode(0o600)).unwrap();
    let held = root.hold(Path::new("/etc/plain")).unwrap();
    let refused = held.set(Some(0), 0, 0o664).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(mode_of(&path), 0o600, "the wider mode is the last step");
}

#[test]
fn the_root_is_a_folder_or_nothing() {
    let (dir, _root) = rig();
    assert!(Root::open(&dir.path().join("etc/plain")).is_err());
    assert!(Root::open(&dir.path().join("none")).is_err());
    assert!(Root::open(&dir.path().join("etc")).is_ok());
}
