use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
};

use sha2::{Digest, Sha256};
use sysdeck_testutil::TempDir;

use super::*;

const NAME: &str = "sysdeck-keyring-prompt";

/// A folder that only this user writes, with the program in it, and who this user is: in a test
/// the trusted user is the one that runs it.
fn installed(content: &[u8]) -> (TempDir, PathBuf, u32) {
    let dir = TempDir::new("owners-installed");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
    let path = dir.path().join(NAME);
    fs::write(&path, content).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    let me = fs::metadata(dir.path()).unwrap().uid();
    (dir, path, me)
}

fn told(path: &Path, content: &[u8]) -> Program {
    Program {
        exe: path.to_str().unwrap().to_owned(),
        hash: Sha256::digest(content).into(),
    }
}

#[test]
fn the_file_of_the_trusted_user_with_the_name_and_the_content_is_the_installed_one() {
    let (_dir, path, me) = installed(b"the prompt");
    assert_eq!(is_installed(&told(&path, b"the prompt"), NAME, me), Ok(()));
}

#[test]
fn another_name_is_not_it_and_neither_is_a_binary_that_was_replaced() {
    let (dir, path, me) = installed(b"the prompt");
    let program = told(&path, b"the prompt");
    assert_eq!(
        is_installed(&program, "sysdeck-keyringd", me),
        Err(NotInstalled::Name)
    );
    let other = dir.path().join("busctl");
    fs::write(&other, b"the prompt").unwrap();
    assert_eq!(
        is_installed(&told(&other, b"the prompt"), NAME, me),
        Err(NotInstalled::Name)
    );
    let replaced = Program {
        exe: format!("{} (deleted)", program.exe),
        ..program
    };
    assert_eq!(is_installed(&replaced, NAME, me), Err(NotInstalled::Name));
}

#[test]
fn a_file_that_holds_something_else_than_what_runs_is_not_it() {
    let (_dir, path, me) = installed(b"the prompt");
    assert_eq!(
        is_installed(&told(&path, b"what really runs"), NAME, me),
        Err(NotInstalled::Content)
    );
}

#[test]
fn a_file_of_another_user_is_not_it() {
    let (_dir, path, me) = installed(b"the prompt");
    let program = told(&path, b"the prompt");
    assert_eq!(
        is_installed(&program, NAME, me + 1),
        Err(NotInstalled::Kept)
    );
}

#[test]
fn a_file_or_a_folder_that_others_can_write_is_not_it() {
    for (file, folder) in [
        (0o775, 0o755),
        (0o757, 0o755),
        (0o755, 0o775),
        (0o755, 0o757),
    ] {
        let (dir, path, me) = installed(b"the prompt");
        fs::set_permissions(&path, fs::Permissions::from_mode(file)).unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(folder)).unwrap();
        assert_eq!(
            is_installed(&told(&path, b"the prompt"), NAME, me),
            Err(NotInstalled::Kept),
            "{file:o} {folder:o}"
        );
    }
}

#[test]
fn a_path_that_is_not_there_a_link_or_a_folder_is_not_it() {
    let (dir, path, me) = installed(b"the prompt");
    let program = told(&path, b"the prompt");
    fs::remove_file(&path).unwrap();
    assert_eq!(is_installed(&program, NAME, me), Err(NotInstalled::File));
    let real = dir.path().join("real");
    fs::write(&real, b"the prompt").unwrap();
    symlink(&real, &path).unwrap();
    assert_eq!(is_installed(&program, NAME, me), Err(NotInstalled::File));
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(is_installed(&program, NAME, me), Err(NotInstalled::File));
    let rootless = Program {
        exe: NAME.to_owned(),
        ..program
    };
    assert_eq!(is_installed(&rootless, NAME, me), Err(NotInstalled::File));
}
