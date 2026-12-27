use std::{
    ffi::OsStr,
    fs::{self, File},
    io::{Read, Write},
    os::unix::net::UnixListener,
    path::PathBuf,
};

use super::*;

/// A folder of the test's own, removed when the test ends however it ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "sysdeck-session-exec-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_identifier_is_the_file_name_of_the_program() {
    assert_eq!(identifier(OsStr::new("/usr/bin/sysdeck-wm")), "sysdeck-wm");
    assert_eq!(identifier(OsStr::new("niri-session")), "niri-session");
    assert_eq!(identifier(OsStr::new("/opt/a_b/c.d-1")), "c.d-1");
}

#[test]
fn nothing_in_the_identifier_can_pass_for_another_field_of_the_header() {
    assert_eq!(identifier(OsStr::new("/bin/a\n\n3\nb c")), "a3bc");
    assert_eq!(identifier(OsStr::new("/bin/sesión")), "sesin");
}

#[test]
fn an_identifier_is_never_empty_or_longer_than_the_limit() {
    assert_eq!(identifier(OsStr::new("/")), "session");
    assert_eq!(identifier(OsStr::new("")), "session");
    assert_eq!(identifier(OsStr::new("/bin/\n ")), "session");
    let long = "x".repeat(MAX_IDENTIFIER + 1);
    assert_eq!(identifier(OsStr::new(&long)), "x".repeat(MAX_IDENTIFIER));
    assert_eq!(MAX_IDENTIFIER, 64);
}

#[test]
fn the_header_has_the_seven_fields_that_journald_reads() {
    assert_eq!(header("sysdeck-wm"), "sysdeck-wm\n\n6\n0\n0\n0\n0\n");
}

#[test]
fn the_stream_says_its_header_first_and_then_what_is_written_to_it() {
    let folder = Folder::new("stream");
    let socket = folder.0.join("stdout");
    let listener = UnixListener::bind(&socket).unwrap();

    let stream = open(&socket, "sysdeck-wm").unwrap();
    let mut session = File::from(stream);
    session.write_all(b"a line of the session\n").unwrap();
    drop(session);

    let (mut journald, _) = listener.accept().unwrap();
    let mut heard = String::new();
    journald.read_to_string(&mut heard).unwrap();
    assert_eq!(
        heard,
        "sysdeck-wm\n\n6\n0\n0\n0\n0\na line of the session\n"
    );
}

#[test]
fn the_stream_cannot_be_read_from() {
    let folder = Folder::new("one-way");
    let socket = folder.0.join("stdout");
    let listener = UnixListener::bind(&socket).unwrap();

    let stream = open(&socket, "sysdeck-wm").unwrap();
    let (mut journald, _) = listener.accept().unwrap();

    // Nothing can be sent to the session through it, and the session reads the end at once.
    assert!(journald.write_all(b"something to read").is_err());
    let mut read = [0u8; 8];
    assert_eq!(File::from(stream).read(&mut read).unwrap(), 0);
}

#[test]
fn a_journal_that_is_not_there_is_an_error() {
    let folder = Folder::new("none");

    assert!(open(&folder.0.join("stdout"), "sysdeck-wm").is_err());
}
