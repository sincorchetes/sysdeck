//! What the real library keeps of a tree that has a little of everything, read back: the mode with
//! its setuid, the owner, the link as it was written, and the entries that cannot be restored.

mod common;

#[cfg(unix)]
mod on_a_real_tree {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::ffi::OsStr;
    use std::fs;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    use std::process::Command;

    use super::common::Real;
    use sysdeck_backup_repo::{EntryKind, Repository, TreePath, contract::Harness};

    #[test]
    fn the_record_of_each_kind_of_entry_is_read_back_exactly() {
        let mut real = Real::new();
        real.put(&[("plain", b"hello"), ("suid", b"x"), ("dir/inner", b"i")]);
        let src = real.source_dir();
        fs::set_permissions(src.join("suid"), fs::Permissions::from_mode(0o4755)).unwrap();
        fs::set_permissions(src.join("dir"), fs::Permissions::from_mode(0o2750)).unwrap();
        symlink("/etc/shadow", src.join("abs")).unwrap();
        symlink("../../../escape", src.join("up")).unwrap();
        symlink(OsStr::from_bytes(b"caf\xe9"), src.join("odd")).unwrap();
        fs::hard_link(src.join("plain"), src.join("again")).unwrap();
        let fifo = Command::new("mkfifo")
            .arg(src.join("fifo"))
            .status()
            .unwrap();
        assert!(fifo.success());
        let id = real.backup().id;
        let me = fs::metadata(src.join("plain")).unwrap();
        let top = real.root().in_snapshot();
        let node = |name: &str| real.repo.node(&id, &top.join(name).unwrap()).unwrap();

        let plain = node("plain");
        assert_eq!((plain.kind, plain.size), (EntryKind::File, 5));
        assert_eq!((plain.uid, plain.gid), (me.uid(), me.gid()));
        assert_eq!(plain.mode, me.mode() & 0o7777);
        assert!(plain.mtime.is_some_and(|t| t > 1_000_000_000));
        assert_eq!(
            node("again").id,
            plain.id,
            "a hard link is the same content"
        );
        assert_eq!(
            node("suid").mode,
            0o4755,
            "the setuid bit is recorded, and it is the writer that drops it"
        );
        let dir = node("dir");
        assert_eq!(
            (dir.kind, dir.mode, dir.size),
            (EntryKind::Folder, 0o2750, 0)
        );
        assert!(dir.id.is_some() && dir.link.is_none());
        assert_eq!(node("abs").link.as_deref(), Some("/etc/shadow"));
        assert_eq!(node("up").link.as_deref(), Some("../../../escape"));
        let odd = node("odd");
        assert_eq!(
            (odd.kind, odd.link),
            (EntryKind::Symlink, None),
            "a target that is not text cannot be restored"
        );
        assert_eq!(node("fifo").kind, EntryKind::Special);
        let inner = real
            .repo
            .node(&id, &top.join("dir").unwrap().join("inner").unwrap())
            .unwrap();
        assert_eq!(inner.size, 1);
        assert!(real.repo.node(&id, &TreePath::root()).unwrap().id.is_some());
    }

    #[test]
    fn extended_attributes_are_counted_and_never_read() {
        let mut real = Real::new();
        real.put(&[("tagged", b"x"), ("bare", b"y")]);
        let tagged = real.source_dir().join("tagged");
        if rustix::fs::setxattr(
            &tagged,
            "user.sysdeck",
            b"v",
            rustix::fs::XattrFlags::empty(),
        )
        .is_err()
        {
            return; // this file system keeps none: nothing to read back
        }
        let id = real.backup().id;
        let top = real.root().in_snapshot();
        let count = |name: &str| {
            real.repo
                .node(&id, &top.join(name).unwrap())
                .unwrap()
                .xattrs
        };
        assert_eq!((count("tagged"), count("bare")), (1, 0));
    }
}

#[cfg(unix)]
mod names {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::common::Real;
    use sysdeck_backup_repo::{Repository, contract::Harness};

    #[test]
    fn a_name_that_is_not_plain_is_hidden_and_counted_in_both_listings() {
        let mut real = Real::new();
        real.put(&[("ok", b"1"), ("line\nbreak", b"2"), ("tab\tname", b"3")]);
        let id = real.backup().id;
        let top = real.root().in_snapshot();
        let listed = real.repo.list_dir(&id, &top).unwrap();
        let nodes = real.repo.list_nodes(&id, &top).unwrap();
        assert_eq!((listed.entries.len(), listed.hidden_names), (1, 2));
        assert_eq!((nodes.entries.len(), nodes.hidden_names), (1, 2));
    }
}
