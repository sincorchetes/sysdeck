#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_capture::{
    MAX_FILE_BYTES, MAX_FILES, MAX_TOTAL_BYTES, Tested, restore_test, unpredictable,
};
use sysdeck_backup_repo::{BackupSpec, FakeRepository, Password, Record, Repository, SourceRoot};

fn repo_with(files: &[(&str, &[u8])]) -> FakeRepository {
    let mut repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let root = SourceRoot::new("/data").unwrap();
    repo.seed(&root, files);
    repo.backup(&BackupSpec::new(root)).unwrap();
    repo
}

fn repo_of_records(records: &[(&str, Record)]) -> FakeRepository {
    let mut repo = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    let root = SourceRoot::new("/data").unwrap();
    repo.seed_records(&root, records);
    repo.backup(&BackupSpec::new(root)).unwrap();
    repo
}

/// A record that says it is `size` bytes and holds one: reading it back cannot give what it claims.
fn claims(size: u64) -> Record {
    Record {
        claimed: Some(size),
        ..Record::file(b"x")
    }
}

fn always(n: u64) -> impl FnMut(u64) -> u64 {
    move |_| n
}

const FIVE: [(&str, &[u8]); 5] = [
    ("a", b"1"),
    ("b", b"22"),
    ("c", b"4444"),
    ("d", b"88888888"),
    ("e", b"1616161616161616"),
];

#[test]
fn nothing_to_read_is_a_test_of_nothing() {
    let empty = FakeRepository::init(&Password::new("a test password".into()).unwrap());
    assert_eq!(
        restore_test(&empty, 3, &mut always(0)),
        Ok(Tested::default())
    );
    let repo = repo_with(&FIVE);
    assert_eq!(
        restore_test(&repo, 0, &mut always(0)),
        Ok(Tested::default()),
        "0 files is not asked for"
    );
    let only_empty = repo_with(&[("empty", b"")]);
    assert_eq!(
        restore_test(&only_empty, 3, &mut always(0)),
        Ok(Tested::default()),
        "a file with nothing in it has nothing to read"
    );
}

#[test]
fn it_reads_back_as_many_as_asked_and_they_read_whole() {
    let repo = repo_with(&FIVE);
    let all = restore_test(&repo, 10, &mut always(0)).unwrap();
    assert_eq!(
        all,
        Tested {
            files: 5,
            bytes: 1 + 2 + 4 + 8 + 16,
            failed: 0
        },
        "asked for more than there are: all of them"
    );
    assert_eq!(restore_test(&repo, 3, &mut always(0)).unwrap().files, 3);
    assert_eq!(restore_test(&repo, 1, &mut always(0)).unwrap().files, 1);
}

#[test]
fn what_is_asked_is_bounded_whatever_the_policy_says() {
    let many: Vec<(String, Vec<u8>)> = (0..30).map(|n| (format!("f{n:02}"), vec![1; 3])).collect();
    let files: Vec<(&str, &[u8])> = many
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    let repo = repo_with(&files);
    let tested = restore_test(&repo, u8::MAX, &mut always(0)).unwrap();
    assert_eq!(tested.files, u32::from(MAX_FILES));
}

#[test]
fn the_sample_is_a_reservoir_so_that_a_late_file_can_be_picked_as_an_early_one() {
    let repo = repo_with(&FIVE);
    // With a source of numbers that always says 0, each file after the first two takes the first place:
    // what is left is the last file and the second.
    assert_eq!(
        restore_test(&repo, 2, &mut always(0)).unwrap().bytes,
        16 + 2
    );
    // With one that always says a place that is not there, the first two stay.
    assert_eq!(
        restore_test(&repo, 2, &mut always(u64::MAX)).unwrap().bytes,
        1 + 2
    );
    // The number asked for is never 0 and is below the number of files seen so far.
    let mut asked = Vec::new();
    let mut spy = |n: u64| {
        asked.push(n);
        0
    };
    restore_test(&repo, 2, &mut spy).unwrap();
    assert_eq!(asked, [3, 4, 5]);
}

#[test]
fn it_finds_the_files_in_the_folders_below() {
    let repo = repo_with(&[("x/y/deep", b"abc"), ("x/near", b"de"), ("top", b"f")]);
    let tested = restore_test(&repo, 10, &mut always(0)).unwrap();
    assert_eq!((tested.files, tested.bytes, tested.failed), (3, 6, 0));
}

#[test]
fn a_file_that_does_not_read_back_as_the_snapshot_says_is_a_failure_not_an_error() {
    let repo = repo_of_records(&[
        ("good", Record::file(b"fine")),
        ("bad", claims(9)),
        ("link", Record::symlink("/etc/passwd")),
        ("dev", Record::special()),
    ]);
    let tested = restore_test(&repo, 10, &mut always(0)).unwrap();
    assert_eq!(
        (tested.files, tested.failed),
        (2, 1),
        "a link and a device are not files, and one of the two files is not whole"
    );
}

#[test]
fn a_file_over_the_limit_is_not_read_and_the_total_is_bounded() {
    let repo = repo_of_records(&[
        ("big", claims(MAX_FILE_BYTES + 1)),
        ("ok", Record::file(b"fine")),
    ]);
    let tested = restore_test(&repo, 10, &mut always(0)).unwrap();
    assert_eq!(
        (tested.files, tested.bytes),
        (1, 4),
        "only the one within the limit"
    );
    // Five files of 60 MiB claimed: the fifth would pass 256 MiB, so four are read.
    let size = 60 << 20;
    assert!(size <= MAX_FILE_BYTES && 4 * size <= MAX_TOTAL_BYTES && 5 * size > MAX_TOTAL_BYTES);
    let sixty: Vec<(String, Record)> = (0..5).map(|n| (format!("f{n}"), claims(size))).collect();
    let records: Vec<(&str, Record)> = sixty.iter().map(|(n, r)| (n.as_str(), r.clone())).collect();
    let repo = repo_of_records(&records);
    let tested = restore_test(&repo, 10, &mut always(0)).unwrap();
    assert_eq!((tested.files, tested.bytes), (4, 4 * size));
    assert_eq!(tested.failed, 4, "they claim what they do not hold");
}

#[test]
fn the_source_of_numbers_stays_below_its_bound_and_is_not_always_the_same() {
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..200 {
        let n = unpredictable(7);
        assert!(n < 7);
        seen.insert(n);
    }
    assert!(seen.len() > 1, "{seen:?}");
    assert_eq!(unpredictable(1), 0);
    assert_eq!(
        unpredictable(0),
        0,
        "a bound of 0 is not a division by zero"
    );
}
