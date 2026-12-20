//! What a restore tells while it goes: the files and bytes that are whole, after each file and never
//! backwards.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::world;
use sysdeck_backup_repo::Record;
use sysdeck_backup_restore::{Dir, Observer, Report, Step, restore};

#[derive(Default)]
struct Told(Vec<(u64, u64)>);

impl Observer for Told {
    fn at(&mut self, _: Step) {}

    fn progress(&mut self, so_far: &Report) {
        self.0.push((so_far.files, so_far.bytes));
    }
}

#[test]
fn it_tells_after_each_file_with_what_is_whole_so_far() {
    let world = world(&[
        ("top/a", Record::file(b"AAAA")),
        ("top/sub/b", Record::file(b"BBBBBB")),
        ("top/sub", Record::folder()),
        ("top/l", Record::symlink("a")),
    ]);
    let mut told = Told::default();
    let target = Dir::open(&world.out()).unwrap();
    let report = restore(&world.repo, &world.request("top"), &target, &mut told).unwrap();
    assert_eq!(
        told.0.len(),
        2,
        "one for each file, none for a folder or a link"
    );
    assert!(told.0[0].0 == 1 && told.0[1] == (2, 10), "{:?}", told.0);
    assert!(told.0[0].1 == 4 || told.0[0].1 == 6);
    assert_eq!(told.0.last(), Some(&(report.files, report.bytes)));
}

#[test]
fn a_restore_that_writes_no_file_tells_nothing() {
    let world = world(&[("top/sub", Record::folder())]);
    let mut told = Told::default();
    let target = Dir::open(&world.out()).unwrap();
    restore(&world.repo, &world.request("top"), &target, &mut told).unwrap();
    assert!(told.0.is_empty());
}
