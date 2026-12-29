//! The program as it is run: its command line, and what it says when there is no display.

use std::process::{Command, Output};

fn softwindow(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sysdeck-softwindow"))
        .args(args)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env("XDG_RUNTIME_DIR", std::env::temp_dir())
        .output()
        .unwrap()
}

#[test]
fn the_version_is_one_line() {
    let out = softwindow(&["--version"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.starts_with("sysdeck-softwindow"), "{text}");
}

#[test]
fn the_help_lists_the_option_and_exits_zero() {
    let out = softwindow(&["--help"]);
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains("--greeter"));
}

#[test]
fn with_no_option_it_says_what_to_give_and_is_a_bad_use() {
    let out = softwindow(&[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8(out.stderr).unwrap().contains("--greeter"));
}

#[test]
fn with_no_display_it_says_so_and_fails() {
    let out = softwindow(&["--greeter"]);
    assert_eq!(out.status.code(), Some(1));
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        said.starts_with("sysdeck-softwindow: there is no display"),
        "{said}"
    );
}
