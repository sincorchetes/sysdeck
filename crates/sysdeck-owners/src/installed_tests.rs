use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
};

use sha2::{Digest, Sha256};
use sysdeck_testutil::TempDir;

use super::*;

const NAME: &str = "sysdeck-keyring-prompt";

/// A folder with the program in it.
fn installed(content: &[u8]) -> (TempDir, PathBuf) {
    let dir = TempDir::new("owners-installed");
    let path = dir.path().join(NAME);
    fs::write(&path, content).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    (dir, path)
}

fn told(path: &Path, content: &[u8]) -> Program {
    Program {
        exe: path.to_str().unwrap().to_owned(),
        hash: Sha256::digest(content).into(),
    }
}

#[test]
fn the_file_with_the_name_and_the_content_is_the_one_that_runs() {
    let (_dir, path) = installed(b"the prompt");
    assert_eq!(
        runs_the_file_at_its_path(&told(&path, b"the prompt"), NAME),
        Ok(())
    );
}

#[test]
fn another_name_is_not_it_and_neither_is_a_binary_that_was_replaced() {
    let (dir, path) = installed(b"the prompt");
    let program = told(&path, b"the prompt");
    assert_eq!(
        runs_the_file_at_its_path(&program, "sysdeck-keyringd"),
        Err(NotAtItsPath::Name)
    );
    let other = dir.path().join("busctl");
    fs::write(&other, b"the prompt").unwrap();
    assert_eq!(
        runs_the_file_at_its_path(&told(&other, b"the prompt"), NAME),
        Err(NotAtItsPath::Name)
    );
    let replaced = Program {
        exe: format!("{} (deleted)", program.exe),
        ..program
    };
    assert_eq!(
        runs_the_file_at_its_path(&replaced, NAME),
        Err(NotAtItsPath::Name)
    );
}

#[test]
fn a_file_that_holds_something_else_than_what_runs_is_not_it() {
    let (_dir, path) = installed(b"the prompt");
    assert_eq!(
        runs_the_file_at_its_path(&told(&path, b"what really runs"), NAME),
        Err(NotAtItsPath::Content)
    );
}

#[test]
fn whose_the_file_is_and_who_can_write_it_is_not_looked_at_here() {
    // That is the probe's to say: this side may be in a namespace where root is nobody.
    let (dir, path) = installed(b"the prompt");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o777)).unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(
        runs_the_file_at_its_path(&told(&path, b"the prompt"), NAME),
        Ok(())
    );
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn a_path_that_is_not_there_a_link_or_a_folder_is_not_it() {
    let (dir, path) = installed(b"the prompt");
    let program = told(&path, b"the prompt");
    fs::remove_file(&path).unwrap();
    assert_eq!(
        runs_the_file_at_its_path(&program, NAME),
        Err(NotAtItsPath::File)
    );
    let real = dir.path().join("real");
    fs::write(&real, b"the prompt").unwrap();
    symlink(&real, &path).unwrap();
    assert_eq!(
        runs_the_file_at_its_path(&program, NAME),
        Err(NotAtItsPath::File)
    );
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(
        runs_the_file_at_its_path(&program, NAME),
        Err(NotAtItsPath::File)
    );
    let rootless = Program {
        exe: NAME.to_owned(),
        ..program
    };
    assert_eq!(
        runs_the_file_at_its_path(&rootless, NAME),
        Err(NotAtItsPath::File)
    );
}
