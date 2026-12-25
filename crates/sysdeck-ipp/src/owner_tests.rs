use std::{
    os::unix::{
        fs::{MetadataExt, PermissionsExt, symlink},
        net::UnixListener,
    },
    path::PathBuf,
};

use super::*;

/// The map of a user namespace that holds the user alone: root is not in it.
const ALONE: &str = "      1000       1000          1\n";
/// The map of the system.
const SYSTEM: &str = "         0          0 4294967295\n";

/// A socket two folders down in a folder of ours, which is removed when the test is over.
struct Tree {
    top: PathBuf,
    inner: PathBuf,
    outer: PathBuf,
    socket: PathBuf,
    _listener: UnixListener,
    mine: u32,
}

impl Tree {
    fn new(label: &str) -> Self {
        let top =
            std::env::temp_dir().join(format!("sysdeck-ipp-owner-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        let outer = top.join("outer");
        let inner = outer.join("inner");
        fs::create_dir_all(&inner).unwrap();
        let socket = inner.join("cups.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let mine = fs::metadata(&top).unwrap().uid();
        let tree = Self {
            top,
            inner,
            outer,
            socket,
            _listener: listener,
            mine,
        };
        tree.mode(&tree.outer, 0o755);
        tree.mode(&tree.inner, 0o755);
        tree
    }

    fn mode(&self, folder: &Path, mode: u32) {
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    }

    /// The owner that is asked for and that nothing here belongs to, as root is for a user that
    /// cannot see it (whoever runs the tests).
    fn asked(&self) -> u32 {
        self.mine + 5000
    }

    /// As a program of someone else sees it: the files are not its own.
    fn not_me(&self) -> Option<u32> {
        Some(self.mine + 1)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.top);
    }
}

#[test]
fn an_id_is_in_the_map_inside_its_range_and_not_at_its_edges() {
    assert!(maps(SYSTEM, 0));
    assert!(maps(ALONE, 1000));
    assert!(!maps(ALONE, 0));
    assert!(!maps(ALONE, 999));
    assert!(!maps(ALONE, 1001));
    assert!(maps("0 100 5\n", 4));
    assert!(!maps("0 100 5\n", 5));
    assert!(maps("10 0 5\n3 3 1\n", 3));
    assert!(!maps("", 0));
    assert!(!maps("not a map\n1 2\n", 1));
}

#[test]
fn the_owner_that_was_asked_for_is_enough() {
    let tree = Tree::new("owner");
    assert!(check_owner_as(&tree.socket, tree.mine, Some(SYSTEM), tree.not_me()).is_ok());
}

#[test]
fn where_root_is_seen_another_owner_is_refused_whatever_the_folders_are() {
    let tree = Tree::new("other");
    let got = check_owner_as(&tree.socket, tree.mine + 1, Some(SYSTEM), tree.not_me());
    assert!(matches!(got, Err(Error::UntrustedPeer)));
}

#[test]
fn where_root_is_not_seen_a_socket_that_is_not_ours_in_closed_folders_is_taken() {
    let tree = Tree::new("hidden");
    assert!(check_owner_as(&tree.socket, tree.asked(), Some(ALONE), tree.not_me()).is_ok());
}

#[test]
fn where_root_is_not_seen_a_socket_of_ours_is_refused() {
    let tree = Tree::new("ours");
    let got = check_owner_as(&tree.socket, tree.asked(), Some(ALONE), Some(tree.mine));
    assert!(matches!(got, Err(Error::UntrustedPeer)));
}

#[test]
fn where_root_is_not_seen_a_folder_that_others_can_write_in_is_refused() {
    for (mode, inside) in [(0o775, true), (0o757, true), (0o775, false), (0o757, false)] {
        let tree = Tree::new("open");
        tree.mode(if inside { &tree.inner } else { &tree.outer }, mode);
        let got = check_owner_as(&tree.socket, tree.asked(), Some(ALONE), tree.not_me());
        assert!(
            matches!(got, Err(Error::UntrustedPeer)),
            "{mode:o} {inside}"
        );
    }
}

#[test]
fn where_root_is_not_seen_a_folder_that_is_a_link_is_refused() {
    let tree = Tree::new("link");
    let real = tree.top.join("real");
    fs::rename(&tree.inner, &real).unwrap();
    symlink(&real, &tree.inner).unwrap();
    let got = check_owner_as(&tree.socket, tree.asked(), Some(ALONE), tree.not_me());
    assert!(matches!(got, Err(Error::UntrustedPeer)));
}

#[test]
fn without_the_map_or_the_user_only_the_owner_counts() {
    let tree = Tree::new("unknown");
    for (map, me) in [(None, tree.not_me()), (Some(ALONE), None), (None, None)] {
        let got = check_owner_as(&tree.socket, tree.asked(), map, me);
        assert!(matches!(got, Err(Error::UntrustedPeer)));
    }
}

#[test]
fn what_is_not_a_socket_is_refused_in_both_places() {
    let tree = Tree::new("file");
    let file = tree.inner.join("file");
    fs::write(&file, b"x").unwrap();
    for map in [SYSTEM, ALONE] {
        let got = check_owner_as(&file, tree.mine, Some(map), tree.not_me());
        assert!(matches!(got, Err(Error::UntrustedPeer)));
    }
}

#[test]
fn this_process_reads_its_own_map_and_is_in_it() {
    let me = fs::metadata(SELF).unwrap().uid();
    assert!(read_map().is_some_and(|map| maps(&map, me)));
}

#[test]
fn a_map_is_read_up_to_its_bound_and_no_further() {
    assert_eq!(MOST_MAP, 16 * 1024);
    let tree = Tree::new("bound");
    let file = tree.inner.join("map");
    fs::write(&file, "0123456789").unwrap();
    assert_eq!(read_up_to(&file, 4).as_deref(), Some("0123"));
    assert_eq!(read_up_to(&file, 10).as_deref(), Some("0123456789"));
    assert_eq!(read_up_to(&tree.inner.join("none"), 10), None);
}
