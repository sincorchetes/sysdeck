use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

/// A new folder of the test, with a name nobody can guess, removed when the test ends, also
/// when it fails.
struct Scratch(
    PathBuf,
    /// Removes the folder when it is dropped.
    #[allow(dead_code)]
    sysdeck_testutil::TempDir,
);

impl Scratch {
    fn new(label: &str) -> Self {
        let dir = sysdeck_testutil::TempDir::new(label);
        prepare(dir.path()).unwrap();
        Self(dir.path().to_owned(), dir)
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn names_are_short_and_plain() {
    let dir = Path::new("/x");
    assert!(path(dir, "login").is_ok() && path(dir, "a_b-9").is_ok());
    for bad in ["", "Login", "a/b", "..", "a.b", "a b", &"n".repeat(33)] {
        assert!(matches!(path(dir, bad), Err(Error::Name)), "{bad}");
    }
    assert!(path(dir, &"n".repeat(32)).is_ok());
    assert_eq!(path(dir, "login").unwrap(), Path::new("/x/login.vault"));
}

#[test]
fn the_folder_is_made_for_the_user_alone() {
    let scratch = Scratch::new("dir");
    let inner = scratch.0.join("a/b");
    prepare(&inner).unwrap();
    assert_eq!(mode(&inner), 0o700);
}

#[test]
fn a_folder_open_to_others_is_refused() {
    let scratch = Scratch::new("open");
    fs::set_permissions(&scratch.0, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(prepare(&scratch.0), Err(Error::Unsafe)));
}

#[test]
fn what_is_written_is_read_back_and_is_the_users_alone() {
    let scratch = Scratch::new("rw");
    let file = path(&scratch.0, "main").unwrap();
    write(&file, b"first").unwrap();
    assert_eq!(read(&file).unwrap().unwrap(), b"first");
    assert_eq!(mode(&file), 0o600);
}

#[test]
fn no_file_is_none() {
    let scratch = Scratch::new("none");
    assert!(read(&path(&scratch.0, "main").unwrap()).unwrap().is_none());
}

#[test]
fn a_second_write_keeps_the_first_as_a_backup() {
    let scratch = Scratch::new("bak");
    let file = path(&scratch.0, "main").unwrap();
    write(&file, b"first").unwrap();
    write(&file, b"second").unwrap();
    write(&file, b"third").unwrap();
    assert_eq!(read(&file).unwrap().unwrap(), b"third");
    assert_eq!(fs::read(sibling(&file, "bak")).unwrap(), b"second");
    assert_eq!(mode(&sibling(&file, "bak")), 0o600);
}

#[test]
fn a_file_made_by_another_program_in_the_meantime_is_never_replaced_by_a_create() {
    let scratch = Scratch::new("create");
    let file = path(&scratch.0, "main").unwrap();
    create(&file, b"first").unwrap();
    assert_eq!(mode(&file), 0o600);
    assert_eq!(read(&file).unwrap().unwrap(), b"first");
    let again = create(&file, b"second");
    assert!(matches!(again, Err(Error::Io(e)) if e.kind() == io::ErrorKind::AlreadyExists));
    assert_eq!(read(&file).unwrap().unwrap(), b"first");
    assert!(
        !sibling(&file, "bak").exists(),
        "no copy: nothing was replaced"
    );
    assert!(!sibling(&file, "tmp").exists());
}

#[test]
fn a_create_of_more_than_a_vault_may_be_is_refused_before_anything_is_written() {
    let scratch = Scratch::new("create-big");
    let file = path(&scratch.0, "main").unwrap();
    let big = vec![0; crate::limits::MAX_FILE + 1];
    assert!(matches!(create(&file, &big), Err(Error::TooBig)));
    assert!(!file.exists() && !sibling(&file, "tmp").exists());
    let exact = vec![0; crate::limits::MAX_FILE];
    create(&file, &exact).unwrap();
    assert_eq!(fs::metadata(&file).unwrap().len(), exact.len() as u64);
}

#[test]
fn nothing_is_left_beside_the_file() {
    let scratch = Scratch::new("clean");
    let file = path(&scratch.0, "main").unwrap();
    write(&file, b"x").unwrap();
    assert!(!sibling(&file, "tmp").exists());
}

#[test]
fn a_stale_temporary_file_does_not_stop_a_write() {
    let scratch = Scratch::new("stale");
    let file = path(&scratch.0, "main").unwrap();
    fs::write(sibling(&file, "tmp"), b"left by a crash").unwrap();
    write(&file, b"fresh").unwrap();
    assert_eq!(read(&file).unwrap().unwrap(), b"fresh");
}

#[test]
fn a_failed_write_leaves_the_file_as_it_was() {
    let scratch = Scratch::new("fail");
    let file = path(&scratch.0, "main").unwrap();
    write(&file, b"first").unwrap();
    fs::create_dir(sibling(&file, "bak")).unwrap();
    fs::write(sibling(&file, "bak").join("x"), b"").unwrap();
    assert!(write(&file, b"second").is_err());
    assert_eq!(read(&file).unwrap().unwrap(), b"first");
    assert!(!sibling(&file, "tmp").exists());
}

#[test]
fn a_file_open_to_others_is_refused() {
    let scratch = Scratch::new("mode");
    let file = path(&scratch.0, "main").unwrap();
    write(&file, b"x").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(read(&file), Err(Error::Unsafe)));
}

#[test]
fn a_link_is_not_followed() {
    let scratch = Scratch::new("link");
    let target = scratch.0.join("target");
    fs::write(&target, b"x").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
    let file = path(&scratch.0, "main").unwrap();
    symlink(&target, &file).unwrap();
    assert!(matches!(read(&file), Err(Error::Unsafe)));
}

#[test]
fn a_file_that_is_too_big_is_not_read() {
    let scratch = Scratch::new("big");
    let file = path(&scratch.0, "main").unwrap();
    let big = File::create(&file).unwrap();
    big.set_len(MAX_FILE as u64 + 1).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(matches!(read(&file), Err(Error::TooBig)));
    let other = path(&scratch.0, "other").unwrap();
    let seen = create(&other, b"x").unwrap();
    assert!(matches!(
        write_if_unchanged(&other, &vec![0; MAX_FILE + 1], &seen),
        Err(Error::TooBig)
    ));
    assert_eq!(read(&other).unwrap().unwrap(), b"x");
}

#[test]
fn a_file_of_the_most_is_taken() {
    let scratch = Scratch::new("most");
    let file = path(&scratch.0, "main").unwrap();
    write(&file, &vec![1; MAX_FILE]).unwrap();
    assert_eq!(read(&file).unwrap().unwrap().len(), MAX_FILE);
    let seen = read_stamped(&file).unwrap().unwrap().1;
    write_if_unchanged(&file, &vec![2; MAX_FILE], &seen).unwrap();
    assert_eq!(read(&file).unwrap().unwrap()[0], 2);
}

#[test]
fn an_error_that_is_not_a_missing_file_is_an_error() {
    let scratch = Scratch::new("notdir");
    let plain = scratch.0.join("plain");
    fs::write(&plain, b"x").unwrap();
    // Not a link and not a missing file: it is what the system said, not "unsafe".
    assert!(matches!(
        read(&plain.join("inside.vault")),
        Err(Error::Io(_))
    ));
}

#[test]
fn what_was_kept_of_the_file_from_before_can_be_taken_away_and_the_file_stays() {
    let scratch = Scratch::new("forget");
    let file = path(&scratch.0, "main").unwrap();
    forget_previous(&file).unwrap();
    write(&file, b"first").unwrap();
    forget_previous(&file).unwrap();
    write(&file, b"second").unwrap();
    assert!(sibling(&file, "bak").exists());

    forget_previous(&file).unwrap();

    assert!(!sibling(&file, "bak").exists());
    assert_eq!(read(&file).unwrap().unwrap(), b"second");
    // A next write keeps the one before it again.
    write(&file, b"third").unwrap();
    assert_eq!(fs::read(sibling(&file, "bak")).unwrap(), b"second");
}

#[test]
fn a_file_from_before_that_cannot_be_taken_away_is_an_error() {
    let scratch = Scratch::new("forget-fails");
    let file = path(&scratch.0, "main").unwrap();
    write(&file, b"first").unwrap();
    // A folder in its place, with something in it, cannot be removed as a file.
    fs::create_dir(sibling(&file, "bak")).unwrap();
    assert!(forget_previous(&file).is_err());
}
