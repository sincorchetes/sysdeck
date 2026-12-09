//! The program as the worker runs it. Dropping privileges for real needs root, so that is for the
//! virtual machine; what is tried here is what it must refuse, and that refusing runs nothing.

use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
};

fn start(arguments: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sysdeck-session-exec"))
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn without_arguments_it_says_how_it_is_used() {
    let output = start(&[], b"");

    assert!(!output.status.success());
    assert!(said(&output).contains("usage"), "{}", said(&output));
}

#[test]
fn an_environment_that_is_not_well_formed_is_refused() {
    // No NUL at the end of the entry.
    let output = start(&["ana", "true"], b"A=1");

    assert!(!output.status.success());
    assert!(said(&output).contains("environment"), "{}", said(&output));
}

#[test]
fn an_environment_that_is_too_long_is_refused_without_being_read_to_the_end() {
    let too_long = vec![b'A'; sysdeck_session_exec::MAX_ENV_BYTES + 10];

    let output = start(&["ana", "true"], &too_long);

    assert!(!output.status.success());
    assert!(
        said(&output).contains("longer than it may be"),
        "{}",
        said(&output)
    );
}

#[test]
fn it_runs_nothing_as_root_or_as_anyone_when_it_is_not_root_and_for_root_when_it_is() {
    // If a session were started this would leave the marker behind.
    let marker: PathBuf =
        std::env::temp_dir().join(format!("sysdeck-session-exec-{}", std::process::id()));
    let command = format!("touch '{}'", marker.display());

    let output = start(&["root", "sh", "-c", &command], b"");

    assert!(!output.status.success());
    assert!(!marker.exists(), "the session was started");
    // As a user that is not root it says so; as root it refuses the user (uid 0).
    let message = said(&output);
    assert!(
        message.contains("root") || message.contains("uid 0"),
        "{message}"
    );
    let _ = fs::remove_file(&marker);
}

#[test]
fn it_says_nothing_about_the_environment_it_was_given() {
    let output = start(&["ana", "true"], b"SECRET_TOKEN=hunter2\0");

    assert!(!said(&output).contains("hunter2"));
    assert!(!said(&output).contains("SECRET_TOKEN"));
}
