#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use sysdeck_backup_capture::{
    Owner, Paths, ToolError, Unready, make_repository, pin_repository, read_pin,
};
use sysdeck_backup_repo::{Password, RepoPath, Repository, RusticRepository};
use sysdeck_testutil::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_sysdeck-backup-init");
const KEY: &str = "a key for the tests, not a real one";

fn paths(dir: &TempDir) -> Paths {
    let at = |name: &str| dir.path().join(name);
    fs::write(at("repository"), at("repo").to_str().unwrap()).unwrap();
    fs::write(at("key"), KEY).unwrap();
    Paths {
        repository: at("repository"),
        pin: at("pin"),
        key: at("key"),
        volumes: at("volumes"),
        mount_root: at("mnt"),
    }
}

fn live_id(paths: &Paths) -> String {
    let folder = RepoPath::new(&fs::read_to_string(&paths.repository).unwrap()).unwrap();
    let repo = RusticRepository::open(&folder, &Password::new(KEY.into()).unwrap()).unwrap();
    repo.pin().id.as_str().to_owned()
}

#[test]
fn init_makes_the_repository_and_pins_its_id_and_nothing_is_overwritten() {
    let dir = TempDir::new("capture-tool");
    let paths = paths(&dir);
    let id = make_repository(&paths, None).unwrap();
    assert_eq!(id.as_str(), live_id(&paths));
    assert_eq!(read_pin(&paths).unwrap(), id);
    let mode = fs::metadata(&paths.pin).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644, "the class reads it: it is not a secret");
    assert!(dir.path().join("repo/sysdeck-marker").is_file());

    assert_eq!(make_repository(&paths, None).err(), Some(ToolError::Exists));
    assert_eq!(pin_repository(&paths).err(), Some(ToolError::Exists));
    assert_eq!(read_pin(&paths).unwrap(), id, "the pin is the same");
}

#[test]
fn a_folder_with_something_in_it_is_not_made_into_a_repository() {
    let dir = TempDir::new("capture-tool-full");
    let paths = paths(&dir);
    fs::create_dir(dir.path().join("repo")).unwrap();
    fs::write(dir.path().join("repo/precious"), b"x").unwrap();
    assert_eq!(make_repository(&paths, None).err(), Some(ToolError::Exists));
    assert!(!paths.pin.exists(), "no pin without a repository");
    assert_eq!(
        fs::read(dir.path().join("repo/precious")).unwrap(),
        b"x",
        "nothing was touched"
    );
}

#[test]
fn pin_takes_the_id_of_a_repository_that_is_already_there() {
    let dir = TempDir::new("capture-tool-pin");
    let paths = paths(&dir);
    let folder = RepoPath::new(dir.path().join("repo").to_str().unwrap()).unwrap();
    RusticRepository::init(&folder, &Password::new(KEY.into()).unwrap()).unwrap();
    fs::remove_file(dir.path().join("repo/sysdeck-marker")).unwrap();
    let id = pin_repository(&paths).unwrap();
    assert!(
        dir.path().join("repo/sysdeck-marker").is_file(),
        "the marker that retention needs is written"
    );
    assert_eq!(id.as_str(), live_id(&paths));
    assert_eq!(read_pin(&paths).unwrap(), id);
}

#[test]
fn what_is_missing_is_told_and_no_pin_is_written() {
    let dir = TempDir::new("capture-tool-missing");
    let paths = paths(&dir);
    fs::remove_file(&paths.key).unwrap();
    assert_eq!(
        make_repository(&paths, None).err(),
        Some(ToolError::Unready(Unready::Key))
    );
    assert_eq!(
        pin_repository(&paths).err(),
        Some(ToolError::Unready(Unready::Key))
    );
    fs::remove_file(&paths.repository).unwrap();
    assert_eq!(
        make_repository(&paths, None).err(),
        Some(ToolError::Unready(Unready::Repository))
    );
    assert!(!paths.pin.exists());
    assert_eq!(read_pin(&paths).err(), Some(Unready::Pin));
    fs::write(&paths.pin, "not an id").unwrap();
    assert_eq!(read_pin(&paths).err(), Some(Unready::Pin));
}

fn tool(dir: &TempDir, args: &[&str]) -> (Option<i32>, String, String) {
    let at = |name: &str| dir.path().join(name).display().to_string();
    let out = Command::new(BIN)
        .args(args)
        .args(["--repository", &at("repository")])
        .args(["--key", &at("key")])
        .args(["--pin", &at("pin")])
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn the_tool_says_the_id_it_pinned_and_refuses_to_do_it_twice() {
    let dir = TempDir::new("capture-tool-bin");
    let paths = paths(&dir);
    let (status, said, err) = tool(&dir, &["init"]);
    assert_eq!(status, Some(0), "{err}");
    assert_eq!(said, format!("pinned {}\n", live_id(&paths)));
    let (status, said, err) = tool(&dir, &["init"]);
    assert_eq!((status, said.as_str()), (Some(1), ""));
    assert!(err.contains("nothing was changed"), "{err}");
    let (status, _, _) = tool(&dir, &["pin"]);
    assert_eq!(status, Some(1));
}

#[test]
fn a_bad_verb_or_option_is_an_error_of_the_program() {
    let dir = TempDir::new("capture-tool-args");
    let _ = paths(&dir);
    assert_eq!(tool(&dir, &["nothing"]).0, Some(2));
    assert_eq!(tool(&dir, &["--bogus"]).0, Some(2));
    let none = Command::new(BIN).output().unwrap();
    assert_eq!(none.status.code(), Some(2));
}

/// A group of this user other than its own, to see an owner change without being root.
fn another_group(own: u32) -> Option<u32> {
    let out = Command::new("id").arg("-G").output().ok()?;
    String::from_utf8(out.stdout)
        .ok()?
        .split_whitespace()
        .filter_map(|g| g.parse::<u32>().ok())
        .find(|g| *g != own)
}

#[test]
fn init_gives_the_new_repository_to_the_owner_it_is_told_and_the_pin_stays_roots() {
    let dir = TempDir::new("capture-tool-owner");
    let paths = paths(&dir);
    let mine = sysdeck_backup_capture::owner_of(dir.path()).unwrap();
    let Some(gid) = another_group(mine.gid) else {
        return;
    };
    let owner = Owner { uid: mine.uid, gid };
    make_repository(&paths, Some(owner)).unwrap();
    let repo = dir.path().join("repo");
    for path in [
        repo.clone(),
        repo.join("config"),
        repo.join("sysdeck-marker"),
        repo.join("keys"),
    ] {
        assert_eq!(
            sysdeck_backup_capture::owner_of(&path).unwrap(),
            owner,
            "{path:?}"
        );
    }
    assert_eq!(
        sysdeck_backup_capture::owner_of(&paths.pin).unwrap().gid,
        mine.gid,
        "the pin is not given away"
    );
}

#[test]
fn an_owner_is_two_numbers() {
    assert_eq!(Owner::parse("7:8"), Some(Owner { uid: 7, gid: 8 }));
    assert_eq!(Owner::parse("0:0"), Some(Owner { uid: 0, gid: 0 }));
    for bad in [
        "",
        "7",
        "7:",
        ":8",
        "a:8",
        "7:b",
        "-1:8",
        "7:8:9",
        "7: 8",
        "+7:8",
        "4294967296:1",
    ] {
        assert_eq!(Owner::parse(bad), None, "{bad:?}");
    }
}

fn own(dir: &TempDir) -> Owner {
    sysdeck_backup_capture::owner_of(dir.path()).unwrap()
}

#[test]
fn a_tree_deeper_than_a_new_repository_is_not_given_away() {
    let dir = TempDir::new("capture-owner-deep");
    let mut deep = dir.path().join("root");
    fs::create_dir(&deep).unwrap();
    let root = deep.clone();
    for level in 0..7 {
        deep = deep.join(format!("d{level}"));
        fs::create_dir(&deep).unwrap();
    }
    assert!(
        sysdeck_backup_capture::give(&root, own(&dir)).is_ok(),
        "the root and seven levels"
    );
    fs::create_dir(deep.join("one-more")).unwrap();
    assert!(
        sysdeck_backup_capture::give(&root, own(&dir)).is_err(),
        "one more"
    );
}

#[test]
fn a_tree_with_too_many_entries_is_not_given_away() {
    let dir = TempDir::new("capture-owner-wide");
    let root = dir.path().join("root");
    fs::create_dir(&root).unwrap();
    for n in 0..9_999 {
        fs::write(root.join(n.to_string()), b"").unwrap();
    }
    assert!(
        sysdeck_backup_capture::give(&root, own(&dir)).is_ok(),
        "10 000 with the folder"
    );
    fs::write(root.join("one-more"), b"").unwrap();
    assert!(sysdeck_backup_capture::give(&root, own(&dir)).is_err());
}
