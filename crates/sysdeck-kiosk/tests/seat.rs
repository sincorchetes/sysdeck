//! The binary as it is run, against the seat that does nothing (`LIBSEAT_BACKEND=noop`): it opens the
//! card through the seat and goes on until what is there is not a card.

#![allow(clippy::unwrap_used)]

use std::process::{Command, Output};

fn kiosk(args: &[&str], backend: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sysdeck-kiosk"))
        .args(args)
        .env("LIBSEAT_BACKEND", backend)
        .output()
        .unwrap()
}

fn said(out: &[u8]) -> String {
    String::from_utf8_lossy(out).into_owned()
}

#[test]
fn a_device_that_the_seat_opens_is_used_as_the_card() {
    let out = kiosk(
        &["--through-seat", "--card", "/dev/null", "--seconds", "1"],
        "noop",
    );
    let (stdout, stderr) = (said(&out.stdout), said(&out.stderr));
    // The seat opened it: the program went on to ask the device what it is, which a file of
    // /dev/null cannot say.
    assert!(
        stdout.contains("/dev/null (driver unknown"),
        "{stdout}\n{stderr}"
    );
    assert_eq!(out.status.code(), Some(1), "{stdout}\n{stderr}");
}

#[test]
fn a_path_that_is_not_a_device_is_refused_before_the_seat_is_asked() {
    let out = kiosk(
        &["--through-seat", "--card", "/etc/passwd", "--seconds", "1"],
        "noop",
    );
    let stderr = said(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("open the card through the seat"),
        "{stderr}"
    );
    assert!(stderr.contains("a device is a file of /dev"), "{stderr}");
}

#[test]
fn a_seat_that_cannot_be_opened_is_said_and_ends_the_run() {
    let out = kiosk(&["--through-seat", "--seconds", "1"], "no-such-backend");
    let stderr = said(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("open the seat"), "{stderr}");
}

#[test]
fn without_the_option_the_seat_is_not_touched() {
    // The card is a file that does not exist: the error is of opening it, not of a seat.
    let out = kiosk(
        &["--card", "/dev/does-not-exist", "--seconds", "1"],
        "no-such-backend",
    );
    let stderr = said(&out.stderr);
    assert!(stderr.contains("open the card"), "{stderr}");
    assert!(!stderr.contains("seat"), "{stderr}");
}
