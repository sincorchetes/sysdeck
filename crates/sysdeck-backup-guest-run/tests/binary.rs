#![allow(clippy::unwrap_used)]

//! The binary itself: its arguments, its exit codes, and the connection on its standard input.

use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Output, Stdio};

fn program() -> Command {
    Command::new(env!("CARGO_BIN_EXE_sysdeck-backup-guest-run"))
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn no_arguments_or_the_wrong_ones_are_the_usage_and_code_two() {
    for args in [
        vec![],
        vec!["serve", "now"],
        vec!["pin"],
        vec!["pin", "not-a-uuid"],
        vec!["--help"],
    ] {
        let output = program().args(&args).stdin(Stdio::null()).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stderr(&output).contains("usage:"), "{args:?}");
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn an_argument_that_is_not_text_is_the_usage_and_no_crash() {
    use std::os::unix::ffi::OsStrExt;
    let output = program()
        .arg(std::ffi::OsStr::from_bytes(&[0xff, 0xfe]))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn serve_with_no_connection_on_its_standard_input_does_nothing() {
    let output = program()
        .arg("serve")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("not a connection"));
}

#[test]
fn serve_takes_the_connection_on_its_standard_input_and_stops_at_a_socket_it_cannot_trust() {
    // The paths of the unit are the real ones: there is no socket of the unit here, so nobody is
    // served, and the connection was nevertheless taken as such.
    let (server, mut client) = UnixStream::pair().unwrap();
    let output = program()
        .arg("serve")
        .stdin(Stdio::from(OwnedFd::from(server)))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("socket of the unit"),
        "{}",
        stderr(&output)
    );
    let mut said = String::new();
    std::io::Read::read_to_string(&mut client, &mut said).unwrap();
    assert!(
        said.is_empty(),
        "nothing is said to a client that was not served"
    );
}
