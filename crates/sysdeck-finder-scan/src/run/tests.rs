#![allow(clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use sysdeck_finder_index::{FILE_NAME, MemoryFilesystem, load};
use sysdeck_testutil::TempDir;

use super::*;

fn plan_in(dir: &TempDir) -> Plan {
    Plan {
        home: PathBuf::from("/home/u"),
        folder: dir.path().join("state").join("sysdeck").join("finder"),
    }
}

#[test]
fn a_pass_writes_the_index_of_the_tree_and_says_what_it_found() {
    let dir = TempDir::new("finder-scan");
    let plan = plan_in(&dir);
    let fs = MemoryFilesystem::new("/home/u")
        .file("/home/u/a.txt")
        .file("/home/u/d/b.txt")
        .unreadable("/home/u/secret");
    let summary = pass(&fs, &plan, 1234).unwrap();
    assert_eq!(
        summary,
        Summary {
            entries: 4,
            skipped: 1,
            partial: false
        }
    );
    let index = load(&plan.folder.join(FILE_NAME)).unwrap();
    assert_eq!(index.scanned_at, 1234);
    assert_eq!(index.entries.len(), 4);
    assert_eq!(index.skipped, 1);
}

#[test]
fn a_home_that_cannot_be_walked_writes_nothing() {
    let dir = TempDir::new("finder-scan");
    let plan = plan_in(&dir);
    let fs = MemoryFilesystem::new("/elsewhere");
    assert_eq!(pass(&fs, &plan, 1), Err(Error::Missing));
    assert!(!plan.folder.exists());
}

#[test]
fn the_folder_is_made_for_the_user_alone_and_an_existing_one_is_kept() {
    let dir = TempDir::new("finder-scan");
    let folder = dir.path().join("a").join("b");
    prepare_folder(&folder).unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder), 0o700);
    fs::write(folder.join("keep"), "x").unwrap();
    prepare_folder(&folder).unwrap();
    assert!(folder.join("keep").exists());
}

#[test]
fn the_line_says_the_three_things_and_how_long_it_took() {
    let said = Summary {
        entries: 1234,
        skipped: 5,
        partial: false,
    }
    .line(Duration::from_millis(2500));
    assert_eq!(said, "1234 names, 5 skipped, in 2.50 s");
    let cut = Summary {
        entries: 2,
        skipped: 0,
        partial: true,
    }
    .line(Duration::from_secs(1));
    assert_eq!(cut, "2 names, 0 skipped, cut short by a bound, in 1.00 s");
}

#[test]
fn the_clock_is_after_this_century_began() {
    assert!(now_seconds() > 1_700_000_000);
}
