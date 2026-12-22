#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! What a round leaves for the service of the backups, on the real program.

mod maintain_world;

use std::fs;

use maintain_world::{World, hold};

#[test]
fn a_round_that_went_well_leaves_it_where_the_service_reads_it() {
    let world = World::new(2);
    let (status, said) = world.run(Some("last=2\ncheck_percent=100\nrestore_files=3\n"));
    assert_eq!(status, Some(0), "{said}");
    assert!(
        said.contains("restore: files=1 bytes=60000 failed=0"),
        "{said}"
    );
    assert_eq!(world.left(), "how=well check=ok restore=ok");
    let mode = std::os::unix::fs::PermissionsExt::mode(
        &fs::metadata(world.at("last")).unwrap().permissions(),
    );
    assert_eq!(mode & 0o777, 0o644, "the user of the service reads it");
}

#[test]
fn without_a_restore_test_in_the_policy_it_is_not_run_and_the_record_says_so() {
    let world = World::new(1);
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("restore: not run"), "{said}");
    assert_eq!(world.left(), "how=well check=ok restore=-");
}

#[test]
fn a_repository_whose_data_is_spoiled_fails_the_check_and_the_restore_test_and_says_both() {
    let world = World::new(1);
    world.spoil_the_data();
    let (status, said) = world.run(Some("last=1\ncheck_percent=100\nrestore_files=2\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(
        said.contains("restore: files=1 bytes=60000 failed=1"),
        "{said}"
    );
    assert!(!said.contains("check: errors=0"), "{said}");
    assert_eq!(world.left(), "how=attention check=failed restore=failed");
}

#[test]
fn a_repository_whose_structure_fails_is_a_failed_check_and_nothing_else_runs() {
    let world = World::new(1);
    fs::remove_dir_all(world.dir.path().join("repo/index")).unwrap();
    let (status, said) = world.run(Some("last=1\nrestore_files=2\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(
        said.contains("retention: stopped by a guard: CheckFailed"),
        "{said}"
    );
    assert!(said.contains("restore: not run"), "{said}");
    assert_eq!(world.left(), "how=attention check=failed restore=-");
}

#[test]
fn a_record_that_cannot_be_written_is_said_and_does_not_change_the_result() {
    let world = World::new(1);
    fs::create_dir(world.at("last")).unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("record: not written"), "{said}");
}

#[test]
fn the_record_says_when_the_round_ended() {
    let world = World::new(1);
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(0), "{said}");
    let text = fs::read_to_string(world.at("last")).unwrap();
    let at: u64 = text
        .strip_prefix("maintained at=")
        .and_then(|rest| rest.split(' ').next())
        .unwrap()
        .parse()
        .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(now >= at && now - at < 120, "{at} against {now}");
}

#[test]
fn a_round_that_fails_in_the_middle_is_left_as_interrupted_and_the_disk_is_not_blamed() {
    let world = World::new(1);
    // A list of snapshots to settle that cannot be trusted stops the round with an error, not a verdict.
    fs::write(
        world.dir.path().join("repo/sysdeck-incomplete"),
        "not an id\n",
    )
    .unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(
        said.contains("failed: the repository is damaged"),
        "the folder answers, so it is not said to have gone away: {said}"
    );
    assert!(!said.contains("went away"), "{said}");
    assert_eq!(world.left(), "how=interrupted check=- restore=-");
}

#[test]
fn a_round_that_a_copy_held_back_leaves_no_word_and_changes_none_that_is_there() {
    // No word before: no word after (and it is still the code that says try later).
    let world = World::new(2);
    let held = hold(&world);
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(75), "{said}");
    assert!(!std::path::Path::new(&world.at("last")).exists());
    drop(held);

    // A round that went well, and then one that is held back: the word is the same bytes.
    let (status, said) = world.run(Some("last=2\ncheck_percent=100\n"));
    assert_eq!(status, Some(0), "{said}");
    let well = fs::read(world.at("last")).unwrap();
    let held = hold(&world);
    assert_eq!(world.run(Some("last=2\n")).0, Some(75));
    assert_eq!(fs::read(world.at("last")).unwrap(), well);
    drop(held);

    // A round that found the data bad, and then one that is held back: the alarm is still there.
    world.spoil_the_data();
    let (status, said) = world.run(Some("last=2\ncheck_percent=100\nrestore_files=2\n"));
    assert_eq!(status, Some(1), "{said}");
    let attention = fs::read(world.at("last")).unwrap();
    assert!(String::from_utf8_lossy(&attention).contains("how=attention"));
    let held = hold(&world);
    assert_eq!(world.run(Some("last=2\n")).0, Some(75));
    assert_eq!(
        fs::read(world.at("last")).unwrap(),
        attention,
        "not wiped out"
    );
    drop(held);
}
