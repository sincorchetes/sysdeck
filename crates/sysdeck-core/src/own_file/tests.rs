use std::os::unix::fs::{PermissionsExt, symlink};

use sysdeck_testutil::TempDir;

use super::*;

const MAX: u64 = 1024;

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_file_that_is_not_there_is_made_for_the_user_alone() {
    let dir = TempDir::new("own-update");
    let file = dir.path().join("deep/er/input.conf");
    update(&file, MAX, |seen| {
        assert_eq!(seen, None);
        Ok(b"one\n".to_vec())
    })
    .unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"one\n");
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let folder = fs::metadata(file.parent().unwrap()).unwrap();
    assert_eq!(folder.permissions().mode() & 0o777, 0o700);
}

#[test]
fn the_change_is_told_what_the_file_holds_and_nothing_else_is_left_behind() {
    let dir = TempDir::new("own-update");
    let file = dir.path().join("input.conf");
    fs::write(&file, b"old").unwrap();
    update(&file, MAX, |seen| {
        assert_eq!(seen, Some(&b"old"[..]));
        Ok(b"new".to_vec())
    })
    .unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"new");
    assert_eq!(names(dir.path()), [".input.conf.lock", "input.conf"]);
}

#[test]
fn an_error_of_the_change_leaves_the_file_as_it_was() {
    let dir = TempDir::new("own-update");
    let file = dir.path().join("input.conf");
    fs::write(&file, b"hand edit").unwrap();
    let refused = update(&file, MAX, |_| Err(io::Error::other("line 3"))).unwrap_err();
    assert_eq!(refused.to_string(), "line 3");
    assert_eq!(fs::read(&file).unwrap(), b"hand edit");
    assert_eq!(names(dir.path()), [".input.conf.lock", "input.conf"]);
}

#[test]
fn a_writer_that_did_not_wait_is_not_overwritten_but_asked_again() {
    let dir = TempDir::new("own-update");
    let file = dir.path().join("input.conf");
    fs::write(&file, b"a").unwrap();
    let mut asked = 0;
    update(&file, MAX, |seen| {
        asked += 1;
        let mut wanted = seen.unwrap().to_vec();
        wanted.push(b'+');
        if asked == 1 {
            // Another program writes after this one read.
            fs::write(&file, b"a-other").unwrap();
        }
        Ok(wanted)
    })
    .unwrap();
    assert_eq!(asked, 2);
    assert_eq!(fs::read(&file).unwrap(), b"a-other+");
}

#[test]
fn a_file_that_keeps_changing_is_given_up_after_the_attempts() {
    let dir = TempDir::new("own-update");
    let file = dir.path().join("input.conf");
    fs::write(&file, b"0").unwrap();
    let mut asked = 0;
    let given_up = update(&file, MAX, |_| {
        asked += 1;
        fs::write(&file, asked.to_string()).unwrap();
        Ok(b"mine".to_vec())
    })
    .unwrap_err();
    assert_eq!(asked, ATTEMPTS);
    assert_eq!(given_up.kind(), io::ErrorKind::WouldBlock);
    assert_eq!(fs::read(&file).unwrap(), ATTEMPTS.to_string().as_bytes());
    assert_eq!(names(dir.path()), [".input.conf.lock", "input.conf"]);
}

#[test]
fn a_file_taken_away_in_between_is_a_change_too() {
    let dir = TempDir::new("own-update");
    let file = dir.path().join("input.conf");
    fs::write(&file, b"a").unwrap();
    let mut asked = 0;
    update(&file, MAX, |seen| {
        asked += 1;
        if asked == 1 {
            fs::remove_file(&file).unwrap();
        } else {
            assert_eq!(seen, None);
        }
        Ok(b"b".to_vec())
    })
    .unwrap();
    assert_eq!(asked, 2);
}

#[test]
fn a_link_is_refused_and_not_followed() {
    let dir = TempDir::new("own-update");
    let real = dir.path().join("real");
    fs::write(&real, b"keep").unwrap();
    let file = dir.path().join("input.conf");
    symlink(&real, &file).unwrap();
    assert!(update(&file, MAX, |_| Ok(b"x".to_vec())).is_err());
    assert_eq!(fs::read(&real).unwrap(), b"keep");
}

#[test]
fn a_link_where_the_temporary_goes_is_not_followed() {
    let dir = TempDir::new("own-update");
    let target = dir.path().join("target");
    fs::write(&target, b"keep").unwrap();
    let file = dir.path().join("input.conf");
    symlink(&target, temporary_of(&file, dir.path())).unwrap();
    update(&file, MAX, |_| Ok(b"x".to_vec())).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"keep");
    assert_eq!(fs::read(&file).unwrap(), b"x");
}

#[test]
fn what_is_not_a_regular_file_or_too_long_is_an_error() {
    let dir = TempDir::new("own-update");
    let file = dir.path().join("input.conf");
    fs::create_dir(&file).unwrap();
    assert!(update(&file, MAX, |_| Ok(Vec::new())).is_err());
    fs::remove_dir(&file).unwrap();

    fs::write(&file, vec![b'x'; MAX as usize]).unwrap();
    update(&file, MAX, |_| Ok(b"ok".to_vec())).unwrap();
    fs::write(&file, vec![b'x'; MAX as usize + 1]).unwrap();
    assert!(update(&file, MAX, |_| Ok(b"ok".to_vec())).is_err());

    fs::write(&file, b"small").unwrap();
    assert!(update(&file, MAX, |_| Ok(vec![b'y'; MAX as usize + 1])).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"small");
    update(&file, MAX, |_| Ok(vec![b'y'; MAX as usize])).unwrap();
    assert_eq!(fs::read(&file).unwrap().len(), MAX as usize);
}

#[test]
fn a_path_with_no_folder_is_an_error() {
    assert!(update(Path::new("/"), MAX, |_| Ok(Vec::new())).is_err());
}
