#![allow(clippy::unwrap_used)]

use std::fs;

use sysdeck_testutil::{TempDir, write_executable};

use super::*;

fn program(dir: &TempDir, script: &str) -> PathBuf {
    let path = dir.path().join("systemd-tmpfiles");
    write_executable(&path, script);
    path
}

#[test]
fn the_program_is_told_to_create_from_that_one_file_with_a_clean_environment() {
    let dir = TempDir::new("grant-run");
    let seen = dir.path().join("seen");
    let script = format!(
        "#!/bin/sh\necho \"$@\" > {seen}\necho \"$PATH|$LC_ALL|$HOME\" >> {seen}\n",
        seen = seen.display()
    );
    let program = program(&dir, &script);
    let mut tmpfiles = SystemdTmpfiles::find(Some(program)).unwrap();
    tmpfiles
        .create(Path::new("/etc/tmpfiles.d/sysdeck-groupd.conf"))
        .unwrap();
    let said = fs::read_to_string(&seen).unwrap();
    let folder = dir.path().display();
    assert_eq!(
        said,
        format!("--create /etc/tmpfiles.d/sysdeck-groupd.conf\n{folder}|C|\n")
    );
}

#[test]
fn a_program_that_fails_says_why_on_one_line() {
    let dir = TempDir::new("grant-fail");
    let script =
        "#!/bin/sh\nprintf 'Failed to resolve group\\n\\033[31msysdeck-group\\n' >&2\nexit 65\n";
    let mut tmpfiles = SystemdTmpfiles::find(Some(program(&dir, script))).unwrap();
    let why = tmpfiles.create(Path::new("/x.conf")).unwrap_err();
    assert_eq!(why, "it said: Failed to resolve group  [31msysdeck-group");
}

#[test]
fn a_program_that_is_not_there_or_not_given_whole_is_not_found() {
    let dir = TempDir::new("grant-none");
    assert!(SystemdTmpfiles::find(Some(dir.path().join("missing"))).is_none());
    assert!(SystemdTmpfiles::find(Some(dir.path().to_owned())).is_none());
    assert!(SystemdTmpfiles::find(Some("systemd-tmpfiles".into())).is_none());
}

#[test]
fn what_cannot_be_run_is_said_so() {
    let dir = TempDir::new("grant-spawn");
    let path = dir.path().join("systemd-tmpfiles");
    fs::write(&path, "not a program").unwrap();
    let mut tmpfiles = SystemdTmpfiles::find(Some(path)).unwrap();
    assert_eq!(
        tmpfiles.create(Path::new("/x.conf")).unwrap_err(),
        "it could not be started"
    );
}

#[test]
fn what_a_program_said_is_cut_and_cleaned() {
    assert_eq!(clean(b""), "nothing");
    assert_eq!(clean(b"  \n"), "nothing");
    assert_eq!(clean(b" a\tb\r\nc \n"), "a b  c");
    assert_eq!(clean(&[b'a', 0xff, b'b']), "a\u{fffd}b");
    let long = "x".repeat(MOST_SAID + 50);
    assert_eq!(clean(long.as_bytes()).len(), MOST_SAID);
    assert_eq!(clean("x".repeat(MOST_SAID).as_bytes()).len(), MOST_SAID);
}

#[test]
fn what_a_program_says_is_read_up_to_its_bound_and_no_further() {
    let dir = TempDir::new("grant-said");
    let much = "#!/bin/sh\ni=0\nwhile [ $i -lt 50 ]; do\n  echo 0123456789012345678901234567890123456789 >&2\n  i=$((i+1))\ndone\nexit 1\n";
    let mut tmpfiles = SystemdTmpfiles::find(Some(program(&dir, much))).unwrap();
    let why = tmpfiles.create(Path::new("/x.conf")).unwrap_err();
    assert!(why.starts_with("it said: 0123456789"), "{why}");

    let too_much = "#!/bin/sh\ni=0\nwhile [ $i -lt 2000 ]; do\n  echo 0123456789012345678901234567890123456789 >&2\n  i=$((i+1))\ndone\nexit 1\n";
    let mut tmpfiles = SystemdTmpfiles::find(Some(program(&dir, too_much))).unwrap();
    assert_eq!(
        tmpfiles.create(Path::new("/x.conf")).unwrap_err(),
        "it said more than is read"
    );
}
