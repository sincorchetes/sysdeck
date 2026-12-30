use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use sysdeck_entry::catalog::Session;
use sysdeck_pam::EnvName;
use sysdeck_session_exec::input::read_until_terminator;

use super::*;
use crate::Account;

/// A folder of the test, removed when it ends, also when it fails.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-worker-keyring-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str, mode: u32) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, b"").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn me() -> u32 {
    fs::metadata(std::env::temp_dir())
        .map(|_| nix::unistd::getuid().as_raw())
        .unwrap()
}

#[test]
fn the_switch_is_a_file_of_the_administrator_that_nobody_else_can_write() {
    let scratch = Scratch::new();
    assert!(enabled(&scratch.file("on", 0o644), me()));
    assert!(enabled(&scratch.file("private", 0o600), me()));
    assert!(
        !enabled(&scratch.file("group", 0o664), me()),
        "the group could write it"
    );
    assert!(
        !enabled(&scratch.file("world", 0o666), me()),
        "anyone could write it"
    );
    assert!(
        !enabled(&scratch.file("other", 0o644), me() + 1),
        "not the owner's"
    );
}

#[test]
fn a_switch_that_is_not_there_or_not_a_file_is_off() {
    let scratch = Scratch::new();
    assert!(!enabled(&scratch.0.join("missing"), me()));
    assert!(!enabled(&scratch.0, me()), "a folder");
    let real = scratch.file("real", 0o644);
    let link = scratch.0.join("link");
    symlink(&real, &link).unwrap();
    assert!(!enabled(&link, me()), "a link is not followed");
}

fn environment() -> Environment {
    let user = UserName::new("ana").unwrap();
    let account = Account {
        uid: 1000,
        home: "/home/ana".into(),
        shell: "/bin/sh".into(),
    };
    let session = Session {
        id: "sway".into(),
        name: "Sway".into(),
        command: vec!["sway".into()],
        desktops: vec![],
    };
    let pam = [sysdeck_pam::EnvVar {
        name: EnvName::new("XDG_RUNTIME_DIR").unwrap(),
        value: b"/run/user/1000".to_vec(),
    }];
    Environment::new(&user, &account, &session, &pam)
}

/// Where a program of the machine is: the script runs with an empty environment, as the real one.
fn program(name: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .unwrap()
}

/// A program that writes down its arguments and its input, in place of `sysdeck-session-exec`.
fn recorder(scratch: &Scratch) -> PathBuf {
    let path = scratch.0.join("exec");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > {dir}/args\n{cat} > {dir}/input.part\n{mv} {dir}/input.part {dir}/input\n",
        dir = scratch.0.display(),
        cat = program("cat").display(),
        mv = program("mv").display()
    );
    // Written by another process: a test of this binary that starts a program while this one is
    // open for writing would make it "busy" to run (`sysdeck_testutil::write_executable`).
    sysdeck_testutil::write_executable(&path, &script);
    path
}

fn wait_for(path: &Path) -> Vec<u8> {
    for _ in 0..500 {
        if let Ok(bytes) = fs::read(path)
            && !bytes.is_empty()
        {
            return bytes;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("{} never came", path.display());
}

#[test]
fn the_helper_is_started_as_the_user_with_the_flag_and_nothing_secret_in_the_arguments() {
    let scratch = Scratch::new();
    let mut giver = KeyringLogin::new(recorder(&scratch), "/libexec/sysdeck-keyring-login");
    let user = UserName::new("ana").unwrap();
    giver
        .give(
            &user,
            &environment(),
            Secret::from_bytes(b"hunter2").unwrap(),
        )
        .unwrap();
    let args = String::from_utf8(wait_for(&scratch.0.join("args"))).unwrap();
    assert_eq!(args, "--keep-input\nana\n/libexec/sysdeck-keyring-login\n");
    assert!(!args.contains("hunter2"));
}

/// What the worker gives `sysdeck-session-exec` is what the table of that program takes: the flag,
/// then the user and the helper, as the request.
#[test]
fn the_arguments_the_worker_gives_are_the_ones_the_table_of_session_exec_reads() {
    let given: Vec<std::ffi::OsString> = ["--keep-input", "ana", "/libexec/sysdeck-keyring-login"]
        .iter()
        .map(std::ffi::OsString::from)
        .collect();
    let invocation =
        sysdeck_session_exec::cli::read(&given, &mut Vec::new(), &mut Vec::new()).unwrap();
    assert!(invocation.keep_input);
    assert_eq!(invocation.arguments, given[1..].to_vec());
}

#[test]
fn the_input_is_the_environment_its_terminator_and_the_password() {
    let scratch = Scratch::new();
    let mut giver = KeyringLogin::new(recorder(&scratch), "/helper");
    let user = UserName::new("ana").unwrap();
    giver
        .give(
            &user,
            &environment(),
            Secret::from_bytes(b"hunter2").unwrap(),
        )
        .unwrap();
    let input = wait_for(&scratch.0.join("input"));
    // Read as `sysdeck-session-exec` reads it: up to the terminator, and not a byte more.
    let mut reader = &input[..];
    let read = read_until_terminator(&mut reader).unwrap();
    assert_eq!(read, environment().input());
    assert_eq!(reader, b"hunter2");
}

#[test]
fn a_helper_that_cannot_be_started_is_an_error_and_nothing_is_left_running() {
    let mut giver = KeyringLogin::new("/nonexistent/sysdeck-session-exec", "/helper");
    let user = UserName::new("ana").unwrap();
    let given = giver.give(&user, &environment(), Secret::from_bytes(b"x").unwrap());
    assert!(given.is_err());
}

#[test]
fn a_helper_that_ends_without_reading_does_not_hold_anything_up() {
    let scratch = Scratch::new();
    let path = scratch.0.join("exec");
    sysdeck_testutil::write_executable(&path, "#!/bin/sh\nexit 0\n");
    let mut giver = KeyringLogin::new(path, "/helper");
    let user = UserName::new("ana").unwrap();
    // A password that is not read: the write fails in its own thread and the call returned already.
    giver
        .give(
            &user,
            &environment(),
            Secret::from_bytes(b"hunter2").unwrap(),
        )
        .unwrap();
}
