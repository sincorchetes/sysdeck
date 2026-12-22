#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The bounds of the restore test, each at its edge: the walk that looks for files, the files it keeps and
//! the bytes it reads.

use sysdeck_backup_capture::{
    Bounds, MAX_FILE_BYTES, MAX_TOTAL_BYTES, Tested, restore_test, restore_test_within,
};
use sysdeck_backup_repo::{BackupSpec, FakeRepository, Password, Record, Repository, SourceRoot};

fn repo_of(records: &[(&str, Record)]) -> FakeRepository {
    let mut repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let root = SourceRoot::new("/data").unwrap();
    repo.seed_records(&root, records);
    repo.backup(&BackupSpec::new(root)).unwrap();
    repo
}

fn files(list: &[(&str, &[u8])]) -> FakeRepository {
    let records: Vec<(&str, Record)> = list.iter().map(|(n, d)| (*n, Record::file(d))).collect();
    repo_of(&records)
}

fn always(n: u64) -> impl FnMut(u64) -> u64 {
    move |_| n
}

const WIDE: Bounds = Bounds {
    folders: 1000,
    entries: 1000,
    depth: 1000,
};

fn seen(repo: &FakeRepository, bounds: &Bounds) -> (u32, u64) {
    let tested = restore_test_within(repo, 10, bounds, &mut always(0)).unwrap();
    (tested.files, tested.bytes)
}

#[test]
fn the_defaults_are_wide_and_the_walk_below_them_finds_everything() {
    let repo = files(&[("a/b/c/d/e/deep", b"1"), ("top", b"22")]);
    assert_eq!(seen(&repo, &Bounds::default()), (2, 3));
    assert_eq!(
        Bounds::default(),
        Bounds {
            folders: 20_000,
            entries: 500_000,
            depth: 64
        }
    );
}

// The tree of a snapshot starts at the root and the folder of the source (`data`) is one level below it,
// so the first level that holds a file is the second one, and the first entry is the folder itself.

#[test]
fn the_walk_goes_down_as_far_as_the_depth_and_no_further() {
    let repo = files(&[("top", b"1"), ("d1/mid", b"22"), ("d1/d2/deep", b"4444")]);
    assert_eq!(
        seen(&repo, &Bounds { depth: 0, ..WIDE }),
        (0, 0),
        "not even the folder of the source"
    );
    assert_eq!(
        seen(&repo, &Bounds { depth: 1, ..WIDE }),
        (1, 1),
        "only what that folder holds"
    );
    assert_eq!(
        seen(&repo, &Bounds { depth: 2, ..WIDE }),
        (2, 3),
        "and the folder in it, not the one in that"
    );
    assert_eq!(seen(&repo, &Bounds { depth: 3, ..WIDE }), (3, 7));
}

#[test]
fn the_walk_enters_as_many_folders_as_it_is_told_and_no_more() {
    // Folders are taken last in first out: the root, `data`, then `d2` and last `d1`.
    let repo = files(&[("top", b"1"), ("d1/f1", b"22"), ("d2/f2", b"4444")]);
    assert_eq!(seen(&repo, &Bounds { folders: 4, ..WIDE }), (3, 7));
    assert_eq!(
        seen(&repo, &Bounds { folders: 3, ..WIDE }),
        (2, 5),
        "the root, `data` and one of the two"
    );
    assert_eq!(seen(&repo, &Bounds { folders: 2, ..WIDE }), (1, 1));
    assert_eq!(seen(&repo, &Bounds { folders: 1, ..WIDE }), (0, 0));
}

#[test]
fn the_walk_looks_at_as_many_entries_as_it_is_told_and_stops() {
    let repo = files(&[
        ("a", b"1"),
        ("b", b"22"),
        ("c", b"4444"),
        ("d", b"88888888"),
    ]);
    // The folder `data` is the first entry.
    assert_eq!(seen(&repo, &Bounds { entries: 5, ..WIDE }), (4, 15));
    assert_eq!(
        seen(&repo, &Bounds { entries: 4, ..WIDE }),
        (3, 7),
        "the fifth is past the bound: what was found is kept"
    );
    assert_eq!(seen(&repo, &Bounds { entries: 2, ..WIDE }), (1, 1));
    assert_eq!(seen(&repo, &Bounds { entries: 0, ..WIDE }), (0, 0));
}

#[test]
fn a_place_that_is_the_size_of_the_sample_is_not_a_place_that_is_not_there() {
    let repo = files(&[("a", b"1"), ("b", b"22"), ("c", b"4444")]);
    // The source of numbers says 2 when 2 are kept: that is not a place in the sample (0 and 1 are).
    let tested = restore_test(&repo, 2, &mut always(2)).unwrap();
    assert_eq!((tested.files, tested.bytes), (2, 3));
}

fn exactly(size: u64) -> Record {
    Record {
        claimed: Some(size),
        ..Record::file(b"x")
    }
}

#[test]
fn the_file_of_the_most_that_is_allowed_is_read_and_the_total_is_met_exactly() {
    let one = repo_of(&[("only", exactly(MAX_FILE_BYTES))]);
    let tested = restore_test(&one, 3, &mut always(0)).unwrap();
    assert_eq!(
        tested,
        Tested {
            files: 1,
            bytes: MAX_FILE_BYTES,
            failed: 1
        },
        "a file of exactly the most is read (and it claims what it does not hold)"
    );
    assert_eq!(MAX_TOTAL_BYTES, 4 * MAX_FILE_BYTES);
    let five: Vec<(String, Record)> = (0..5)
        .map(|n| (format!("f{n}"), exactly(MAX_FILE_BYTES)))
        .collect();
    let records: Vec<(&str, Record)> = five.iter().map(|(n, r)| (n.as_str(), r.clone())).collect();
    let tested = restore_test(&repo_of(&records), 10, &mut always(0)).unwrap();
    assert_eq!(
        (tested.files, tested.bytes),
        (4, MAX_TOTAL_BYTES),
        "four reach the total exactly; the fifth would pass it"
    );
}
