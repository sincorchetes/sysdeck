//! The class that restores, on a fake repository and a folder of its own: who it gives to, what it
//! refuses, where the folder ends up and what it leaves behind.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod restorer_world;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

use restorer_world::world;
use sysdeck_backup_wire::Restorer;

#[test]
fn a_restore_ends_in_the_folder_of_the_person_whole_shut_and_theirs_and_leaves_no_work_behind() {
    let mut w = world(None);
    let mut told = Vec::new();
    let request = w.request(0xab);
    let counts = w.restorer.restore(&request, &mut |p| told.push(p)).unwrap();
    assert_eq!(
        told.last().map(|p| (p.files, p.bytes)),
        Some((2, 8)),
        "{told:?}"
    );
    assert_eq!(
        (
            counts.files,
            counts.folders,
            counts.links,
            counts.links_skipped
        ),
        (2, 2, 1, 1)
    );
    assert_eq!((counts.special_bits_cleared, counts.bytes), (1, 8));
    let place = w.root().join(w.uid.to_string()).join("00000000000000ab");
    assert_eq!(fs::read(place.join("top/a.txt")).unwrap(), b"hello");
    assert_eq!(fs::read(place.join("top/sub/b.txt")).unwrap(), b"bee");
    assert_eq!(
        fs::read_link(place.join("top/l")).unwrap().to_str(),
        Some("a.txt")
    );
    let mode = |p: &std::path::Path| fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777;
    assert_eq!(
        mode(&place),
        0o700,
        "the folder of the run is shut to everybody else"
    );
    assert_eq!(
        mode(&w.root().join(w.uid.to_string())),
        0o711,
        "and the folder of the person is entered and not listed"
    );
    assert_eq!(
        mode(&place.join("top/a.txt")),
        0o755,
        "without the setuid bit"
    );
    assert_eq!(fs::metadata(&place).unwrap().uid(), w.uid);
    let left = w.left();
    assert!(
        left.iter()
            .all(|p| !p.contains("00000000000000ab") || p.starts_with(&w.uid.to_string())),
        "{left:?}"
    );
    assert_eq!(
        fs::read_dir(w.root().join(".work")).unwrap().count(),
        0,
        "no work is left"
    );
}
