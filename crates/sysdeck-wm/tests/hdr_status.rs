#![allow(clippy::unwrap_used)]

//! `sysdeck-wm --hdr-status` as a program: what it prints and the exit code of each answer, with a folder
//! of session that is made for the test. It only reads, so no screen and no card are needed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A folder of this test only, taken away when it ends, also if it ends by failing.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("sysdeck-hdr-status-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn session(&self) -> PathBuf {
        self.0.join("sysdeck-wm").join("wayland-test")
    }

    fn write(&self, text: impl AsRef<[u8]>) {
        fs::create_dir_all(self.session()).unwrap();
        fs::write(self.session().join("hdr"), text).unwrap();
    }

    /// The program, in this home and in the session `wayland-test`.
    fn ask(&self) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sysdeck-wm"))
            .arg("--hdr-status")
            .env_clear()
            .env("HOME", &self.0)
            .env("XDG_RUNTIME_DIR", &self.0)
            .env("WAYLAND_DISPLAY", "wayland-test")
            .output()
            .unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn said(output: &Output) -> (String, String, Option<i32>) {
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code(),
    )
}

#[test]
fn the_monitors_are_told_one_for_each_line() {
    let home = Home::new("monitors");
    home.write("HDMI-A-1 hdr\neDP-1 sdr\nDP-2 refused-modeset\n");
    let (out, err, code) = said(&home.ask());
    assert_eq!(code, Some(0), "{err}");
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(
        lines.first(),
        Some(&"HDMI-A-1: HDR10 (PQ, BT.2020, ten bits)")
    );
    assert_eq!(lines.get(1), Some(&"eDP-1: SDR"));
    assert!(lines.get(2).is_some_and(|line| line.starts_with("DP-2: SDR, HDR was refused (the modeset failed)")));
    assert!(err.is_empty(), "{err}");
}

#[test]
fn without_a_file_it_says_it_was_not_asked_for_and_starts_nothing() {
    let home = Home::new("not-asked");
    let (out, err, code) = said(&home.ask());
    assert_eq!(code, Some(1));
    assert!(out.is_empty());
    assert!(err.contains("SYSDECK_WM_HDR=1"), "{err}");
    assert!(!err.contains("listening on"), "it started a session: {err}");
}

#[test]
fn a_file_that_is_not_what_the_compositor_writes_is_a_different_answer() {
    let home = Home::new("unreadable");
    home.write([0xff, 0xfe, 0x00]);
    let (_, err, code) = said(&home.ask());
    assert_eq!(code, Some(3));
    assert!(err.contains("not what the compositor writes"), "{err}");
}

#[test]
fn a_file_with_no_monitors_says_so() {
    let home = Home::new("none");
    home.write("# nothing\n");
    let (out, _, code) = said(&home.ask());
    assert_eq!(code, Some(0));
    assert_eq!(out, "No monitor is lit.\n");
}

#[test]
fn without_a_session_there_is_nothing_to_ask() {
    let home = Home::new("no-session");
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck-wm"))
        .arg("--hdr-status")
        .env_clear()
        .env("HOME", &home.0)
        .env("XDG_RUNTIME_DIR", Path::new(&home.0))
        .output()
        .unwrap();
    let (_, err, code) = said(&output);
    assert_eq!(code, Some(2));
    assert!(err.contains("no session"), "{err}");
}
