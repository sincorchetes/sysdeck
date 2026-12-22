#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod maintain_world;

use std::fs;
use std::process::Command;

use maintain_world::{BIN, World};
use sysdeck_backup_key::Confirmation;
use sysdeck_backup_repo::Repository;

#[test]
fn a_round_forgets_prunes_checks_and_says_only_counts() {
    let world = World::new(3);
    let (status, said) = world.run(Some("last=1\ncheck_percent=100\n"));
    assert_eq!(status, Some(0), "{said}");
    assert!(
        said.contains("incomplete: forgotten=0 gone=0 kept=0"),
        "{said}"
    );
    assert!(said.contains("retention: forgotten=2"), "{said}");
    assert!(said.contains("prune: packs="), "{said}");
    assert!(said.contains("check: errors=0 warnings=0"), "{said}");
    assert_eq!(world.repo.snapshots().unwrap().len(), 1);
    assert!(
        !said.contains(world.dir.path().to_str().unwrap()),
        "no path of ours or the system's: {said}"
    );
}

#[test]
fn with_no_policy_file_nothing_is_forgotten() {
    let world = World::new(2);
    let (status, said) = world.run(None);
    assert_eq!(status, Some(0), "{said}");
    assert!(said.contains("retention: not run"), "{said}");
    assert_eq!(world.repo.snapshots().unwrap().len(), 2);
}

#[test]
fn a_repository_that_a_copy_holds_ends_with_the_code_that_says_try_later() {
    let world = World::new(2);
    let holder = fs::File::options()
        .create(true)
        .append(true)
        .open(world.dir.path().join("repo/sysdeck-lock"))
        .unwrap();
    holder.lock_shared().unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(75), "{said}");
    assert_eq!(
        world.repo.snapshots().unwrap().len(),
        2,
        "nothing was forgotten"
    );
    drop(holder);
    assert_eq!(world.run(Some("last=1\n")).0, Some(0));
}

#[test]
fn a_policy_that_is_wrong_or_a_repository_that_is_not_the_pinned_one_stops_everything() {
    let world = World::new(2);
    let (status, said) = world.run(Some("last=banana\n"));
    assert_eq!(
        (status, said.as_str()),
        (Some(2), "the policy is wrong: nothing was done\n")
    );
    fs::write(world.at("pin"), "2".repeat(64)).unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(said.contains("not the pinned repository"), "{said}");
    assert_eq!(world.repo.snapshots().unwrap().len(), 2);
    fs::remove_file(world.at("pin")).unwrap();
    assert_eq!(
        world.run(Some("last=1\n")).0,
        Some(1),
        "no pin, no maintenance"
    );
}

#[test]
fn a_guard_that_stops_it_is_for_somebody_to_look_at() {
    let world = World::new(2);
    fs::remove_file(world.dir.path().join("repo/sysdeck-marker")).unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(said.contains("stopped by a guard"), "{said}");
    assert_eq!(world.repo.snapshots().unwrap().len(), 2);
}

#[test]
fn a_bad_option_is_an_error_of_the_program() {
    let out = Command::new(BIN).arg("--bogus").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = Command::new(BIN).arg("--policy").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn without_a_confirmed_recovery_key_the_round_does_nothing() {
    let world = World::new(2);
    fs::remove_file(world.at("recovery")).unwrap();
    let (status, said) = world.run(Some("last=1\n"));
    assert_eq!(status, Some(1), "{said}");
    assert!(said.contains("Recovery"), "{said}");
    assert_eq!(
        world.repo.snapshots().unwrap().len(),
        2,
        "nothing was forgotten"
    );
    let other = Confirmation {
        repository: sysdeck_backup_repo::RepoId::new(&"3".repeat(64)).unwrap(),
        at: 1,
    };
    fs::write(world.at("recovery"), other.encode()).unwrap();
    assert_eq!(
        world.run(Some("last=1\n")).0,
        Some(1),
        "the confirmation of another repository"
    );
    assert_eq!(world.repo.snapshots().unwrap().len(), 2);
}
