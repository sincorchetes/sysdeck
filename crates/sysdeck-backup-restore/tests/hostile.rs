//! A repository made on purpose to hurt: each case is asserted on the disk afterwards, and what is
//! asserted is the **absence** of the harm and not only an error.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

use common::{tree, world};
use sysdeck_backup_repo::Record;

fn mode(path: &std::path::Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn a_link_that_leaves_the_restore_is_not_made_and_one_that_stays_is_made_as_data() {
    let w = world(&[
        ("top/real", Record::file(b"r")),
        ("top/abs", Record::symlink("/etc/shadow")),
        ("top/up", Record::symlink("../../../escape")),
        ("top/sub/deep", Record::symlink("../../../../x")),
        ("top/ok", Record::symlink("real")),
        ("top/sub/back", Record::symlink("../real")),
        ("top/root", Record::symlink("..")),
        ("top/empty", Record::symlink("")),
    ]);
    let report = w.restore("top").unwrap();
    let seen: Vec<String> = tree(&w.out()).into_iter().map(|(p, _)| p).collect();
    assert_eq!(
        seen,
        [
            "top",
            "top/ok",
            "top/real",
            "top/root",
            "top/sub",
            "top/sub/back"
        ],
        "{seen:?}"
    );
    assert_eq!(
        fs::read_link(w.out().join("top/ok")).unwrap().to_str(),
        Some("real")
    );
    assert_eq!(
        fs::read_link(w.out().join("top/sub/back"))
            .unwrap()
            .to_str(),
        Some("../real")
    );
    assert_eq!((report.links, report.links_skipped), (3, 4));
    assert_eq!(
        fs::read_dir(w.outside()).unwrap().count(),
        0,
        "nothing was made outside"
    );
}

#[test]
fn nothing_is_written_through_a_link_that_the_repository_names() {
    let w = world(&[
        ("top/d", Record::symlink("/tmp/sysdeck-restore-never")),
        ("top/d/x", Record::file(b"through")),
        ("top/e", Record::symlink("sub")),
        ("top/e/z", Record::file(b"through a made link")),
        ("top/sub/y", Record::file(b"y")),
    ]);
    w.restore("top").unwrap();
    // The link that leaves is not made, and what the record puts under it is not written anywhere.
    assert!(fs::symlink_metadata(w.out().join("top/d")).is_err());
    assert!(!std::path::Path::new("/tmp/sysdeck-restore-never").exists());
    // A link that stays is made as data: what is "under" it is only what is under `sub`.
    assert!(
        fs::symlink_metadata(w.out().join("top/e"))
            .unwrap()
            .is_symlink()
    );
    assert_eq!(fs::read(w.out().join("top/sub/y")).unwrap(), b"y");
    assert!(
        !w.out().join("top/sub/z").exists(),
        "the file that the record puts under a link is not written"
    );
    assert_eq!(fs::read_dir(w.outside()).unwrap().count(), 0);
}

#[test]
fn setuid_setgid_and_sticky_are_never_given_and_write_for_everybody_either() {
    let w = world(&[
        ("t/suid", Record::file(b"x").mode(0o4755)),
        ("t/sgid", Record::file(b"x").mode(0o2755)),
        ("t/sticky", Record::file(b"x").mode(0o1755)),
        ("t/open", Record::file(b"x").mode(0o666)),
        ("t/plain", Record::file(b"x").mode(0o640)),
        ("t/dir", Record::folder().mode(0o2777)),
        ("t/dir/inner", Record::file(b"i").mode(0o7777)),
        ("t/locked", Record::file(b"l").mode(0o000)),
    ]);
    let report = w.restore("t").unwrap();
    let at = |name: &str| mode(&w.out().join("t").join(name));
    assert_eq!(
        (at("suid"), at("sgid"), at("sticky")),
        (0o755, 0o755, 0o755)
    );
    assert_eq!(
        (at("open"), at("plain"), at("locked")),
        (0o664, 0o640, 0o000)
    );
    assert_eq!(
        at("dir"),
        0o775,
        "a folder keeps what is left, and the person who gets it can enter"
    );
    assert_eq!(at("dir/inner"), 0o775);
    assert_eq!(
        report.special_bits_cleared, 5,
        "suid, sgid, sticky, dir, inner"
    );
    assert_eq!(report.world_write_cleared, 3, "open, dir, inner");
    for (path, _) in tree(&w.out()) {
        assert_eq!(mode(&w.out().join(&path)) & 0o7002, 0, "{path}");
    }
}

#[test]
fn the_owner_is_whoever_runs_and_never_the_one_that_the_record_names() {
    let w = world(&[
        ("t/root", Record::file(b"x").owner(0, 0)),
        ("t/other", Record::file(b"x").owner(4242, 4242).xattrs(2)),
        ("t/dir", Record::folder().owner(0, 0)),
    ]);
    w.restore("t").unwrap();
    let me = fs::metadata(w.out()).unwrap();
    for (path, _) in tree(&w.out()) {
        let meta = fs::symlink_metadata(w.out().join(&path)).unwrap();
        assert_eq!((meta.uid(), meta.gid()), (me.uid(), me.gid()), "{path}");
    }
}

#[test]
fn extended_attributes_and_acls_are_counted_and_none_is_written() {
    let w = world(&[
        ("t/f", Record::file(b"x").xattrs(3)),
        ("t/g", Record::file(b"y").xattrs(1)),
    ]);
    let report = w.restore("t").unwrap();
    assert_eq!(report.xattrs_dropped, 4);
    for name in ["f", "g"] {
        let file = fs::File::open(w.out().join("t").join(name)).unwrap();
        let mut list = [0u8; 4096];
        let size = rustix::fs::flistxattr(&file, &mut list).unwrap_or(0);
        let names = String::from_utf8_lossy(&list[..size]).into_owned();
        for forbidden in [
            "user.",
            "trusted.",
            "security.capability",
            "system.posix_acl",
        ] {
            assert!(!names.contains(forbidden), "{name}: {names:?}");
        }
    }
}

#[test]
fn a_device_a_fifo_and_a_socket_are_counted_and_never_made() {
    let w = world(&[
        ("t/dev", Record::special().mode(0o666)),
        ("t/fifo", Record::special()),
        ("t/plain", Record::file(b"p")),
    ]);
    let report = w.restore("t").unwrap();
    assert_eq!(report.specials_skipped, 2);
    let seen: Vec<String> = tree(&w.out()).into_iter().map(|(p, _)| p).collect();
    assert_eq!(seen, ["t", "t/plain"]);
}

#[test]
fn a_name_that_the_repository_layer_forgot_to_keep_out_is_kept_out_here_too() {
    let long = "x".repeat(256);
    let w = common::world_with(
        &[
            ("top/ok", Record::file(b"1")),
            ("top//empty", Record::file(b"2")),
            ("top/.", Record::file(b"3")),
            ("top/..", Record::file(b"4")),
            (&format!("top/{long}"), Record::file(b"5")),
            ("top/back\\slash", Record::file(b"6")),
            ("top/nul\0name", Record::file(b"7")),
        ],
        true,
    );
    let report = w.restore("top").unwrap();
    let seen: Vec<String> = tree(&w.out()).into_iter().map(|(p, _)| p).collect();
    assert_eq!(seen, ["top", "top/ok"], "{seen:?}");
    assert_eq!(
        report.names_refused, 6,
        "the empty one, `.`, `..`, the long one, the backslash and the NUL"
    );
    assert_eq!(fs::read_dir(w.outside()).unwrap().count(), 0);
}

#[test]
fn the_time_of_the_record_is_the_time_of_what_is_written() {
    let w = world(&[
        ("top", Record::folder()),
        ("top/f", Record::file(b"x")),
        ("top/sub", Record::folder()),
        ("top/sub/g", Record::file(b"y")),
    ]);
    w.restore("top").unwrap();
    for path in ["top", "top/f", "top/sub", "top/sub/g"] {
        let modified = fs::metadata(w.out().join(path))
            .unwrap()
            .modified()
            .unwrap();
        let seconds = modified
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert_eq!(seconds, 1_700_000_000, "{path}");
    }
}
