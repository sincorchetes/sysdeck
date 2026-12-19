#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::process::Command;

use common::World;
use sysdeck_backup_key::Confirmation;
use sysdeck_backup_repo::RepoId;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-custody");

fn run(world: &World, args: &[&str]) -> (Option<i32>, String, String) {
    let l = &world.layout;
    let out = Command::new(BIN)
        .args(args)
        .args(["--repository", l.paths.repository.to_str().unwrap()])
        .args(["--pin", l.paths.pin.to_str().unwrap()])
        .args(["--recovery", l.paths.recovery.to_str().unwrap()])
        .args(["--credential", l.credential.to_str().unwrap()])
        .args(["--sealing", l.sealing.to_str().unwrap()])
        .args(["--from", l.legacy_key.to_str().unwrap()])
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn the_status_works_without_a_terminal_and_ends_well_only_if_all_is_well() {
    let world = World::new();
    let (status, said, _) = run(&world, &["status"]);
    assert_eq!(status, Some(1));
    assert!(
        said.contains("sealed: no") && said.contains("pinned: no"),
        "{said}"
    );
    assert!(said.contains("recovery key: not confirmed"), "{said}");
    fs::write(&world.layout.legacy_key, "k").unwrap();
    assert!(
        run(&world, &["status"])
            .1
            .contains("a key in a plain file is still there")
    );
    fs::write(&world.layout.credential, "x").unwrap();
    fs::write(&world.layout.sealing, "host\n").unwrap();
    let id = RepoId::new(&"a".repeat(64)).unwrap();
    fs::write(&world.layout.paths.pin, format!("{}\n", id.as_str())).unwrap();
    fs::write(
        &world.layout.paths.recovery,
        Confirmation {
            repository: id,
            at: 42,
        }
        .encode(),
    )
    .unwrap();
    let (status, said, _) = run(&world, &["status"]);
    assert_eq!(status, Some(1), "the plain key is still there: {said}");
    assert!(
        said.contains("sealed: host") && said.contains("confirmed at 42"),
        "{said}"
    );
    fs::remove_file(&world.layout.legacy_key).unwrap();
    assert_eq!(run(&world, &["status"]).0, Some(0));
}

#[test]
fn setting_up_needs_a_terminal_because_the_recovery_key_is_shown_once() {
    let world = World::new();
    for verb in ["setup", "seal"] {
        let (status, said, err) = run(&world, &[verb]);
        assert_eq!((status, said.as_str()), (Some(2), ""), "{verb}");
        assert!(err.contains("needs a terminal"), "{err}");
    }
    assert!(
        !world.layout.credential.exists() && !world.repo_dir().exists(),
        "nothing was done"
    );
}

#[test]
fn a_bad_verb_or_option_is_an_error_of_the_program() {
    let world = World::new();
    assert_eq!(run(&world, &["nothing"]).0, Some(2));
    assert_eq!(run(&world, &["--bogus"]).0, Some(2));
    assert_eq!(run(&world, &["status", "--owner", "x"]).0, Some(2));
    assert_eq!(Command::new(BIN).output().unwrap().status.code(), Some(2));
    assert_eq!(
        Command::new(BIN)
            .args(["status", "--pin"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}
