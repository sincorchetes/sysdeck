//! The program, run as the compositor runs it: what it hands to the program that takes its place,
//! what that program can write, and what it does when it cannot confine.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const WRAPPER: &str = env!("CARGO_BIN_EXE_sysdeck-xwayland-confine");

/// What the program that is run tries, said line by line.
const SCRIPT: &str = r#"
printf 'runtime=%s\n' "$XDG_RUNTIME_DIR"
printf 'wayland=%s\n' "$WAYLAND_DISPLAY"
printf 'args=%s|%s\n' "$1" "$2"
echo in > "$XDG_RUNTIME_DIR/file" 2>/dev/null && echo private=written || echo private=refused
echo in > "$HOME/.cache/mesa_shader_cache/file" 2>/dev/null && echo cache=written || echo cache=refused
echo in > "$HOME/file" 2>/dev/null && echo home=written || echo home=refused
echo in > "$REAL_RUNTIME/file" 2>/dev/null && echo session=written || echo session=refused
echo in > "$EXTRA/file" 2>/dev/null && echo extra=written || echo extra=refused
"#;

/// A session of the test: a home and a runtime directory, both closed, removed with it.
struct Session {
    root: PathBuf,
}

impl Session {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "sysdeck-xwayland-confine-it-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        for folder in ["home", "run", "extra"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        Self { root }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(WRAPPER);
        command
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", self.root.join("home"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("WAYLAND_DISPLAY", "wayland-1")
            .env("REAL_RUNTIME", self.root.join("run"))
            .env("EXTRA", self.root.join("extra"));
        command
    }

    fn marker(&self) -> PathBuf {
        self.root.join("ran")
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn complained(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn without_landlock(output: &Output) -> bool {
    complained(output).contains("no Landlock")
}

fn line<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
}

fn run_script(session: &Session, options: &[&str]) -> Output {
    session
        .command()
        .args(options)
        .args(["sh", "-c", SCRIPT, "sh", "first one", "-listenfd"])
        .output()
        .unwrap()
}

#[test]
fn the_program_is_told_its_own_runtime_folder_and_the_whole_socket_and_gets_its_arguments_as_they_came()
 {
    let session = Session::new("env");
    let output = run_script(&session, &[]);
    assert!(output.status.success(), "{}", complained(&output));
    let out = said(&output);
    let run = session.root.join("run");
    assert_eq!(
        line(&out, "runtime"),
        Some(run.join("sysdeck-xwayland").to_str().unwrap())
    );
    assert_eq!(
        line(&out, "wayland"),
        Some(run.join("wayland-1").to_str().unwrap())
    );
    assert_eq!(line(&out, "args"), Some("first one|-listenfd"));
}

#[test]
fn the_program_writes_only_where_it_was_left_a_place() {
    let session = Session::new("writes");
    fs::create_dir_all(session.root.join("home/.cache")).unwrap();
    let extra = session.root.join("extra");
    let output = run_script(&session, &["--folder", extra.to_str().unwrap()]);
    assert!(output.status.success(), "{}", complained(&output));
    if without_landlock(&output) {
        return;
    }
    let out = said(&output);
    assert_eq!(line(&out, "private"), Some("written"), "{out}");
    assert_eq!(line(&out, "cache"), Some("written"), "{out}");
    assert_eq!(line(&out, "extra"), Some("written"), "{out}");
    assert_eq!(line(&out, "home"), Some("refused"), "{out}");
    assert_eq!(line(&out, "session"), Some("refused"), "{out}");
    assert!(!session.root.join("home/file").exists());
    assert!(!session.root.join("run/file").exists());
    assert!(complained(&output).contains("it can write only in its own folder"));
}

#[test]
fn a_folder_that_is_not_asked_for_is_not_left() {
    let session = Session::new("no-extra");
    let output = run_script(&session, &[]);
    if without_landlock(&output) {
        return;
    }
    assert_eq!(line(&said(&output), "extra"), Some("refused"));
}

#[test]
fn the_private_folder_is_made_closed() {
    let session = Session::new("closed");
    let output = run_script(&session, &[]);
    assert!(output.status.success());
    let mode = std::os::unix::fs::PermissionsExt::mode(
        &fs::metadata(session.root.join("run/sysdeck-xwayland"))
            .unwrap()
            .permissions(),
    );
    assert_eq!(mode & 0o777, 0o700);
}

fn nothing_ran_and_it_failed(session: &Session, output: &Output, said: &str) {
    assert!(!output.status.success(), "{}", complained(output));
    assert!(complained(output).contains(said), "{}", complained(output));
    assert!(!session.marker().exists());
}

fn touch_marker(session: &Session, options: &[&str]) -> Output {
    let marker = session.marker();
    session
        .command()
        .args(options)
        .args(["touch", marker.to_str().unwrap()])
        .output()
        .unwrap()
}

#[test]
fn a_folder_asked_for_that_is_not_there_runs_nothing() {
    let session = Session::new("missing");
    let gone = session.root.join("gone");
    let output = touch_marker(&session, &["--folder", gone.to_str().unwrap()]);
    nothing_ran_and_it_failed(&session, &output, "gone");
}

#[test]
fn a_session_with_no_runtime_directory_runs_nothing() {
    let session = Session::new("no-runtime");
    let marker = session.marker();
    let output = session
        .command()
        .env("XDG_RUNTIME_DIR", "relative")
        .args(["touch", marker.to_str().unwrap()])
        .output()
        .unwrap();
    nothing_ran_and_it_failed(&session, &output, "XDG_RUNTIME_DIR");
}

#[test]
fn a_link_in_place_of_the_private_folder_runs_nothing() {
    let session = Session::new("link");
    std::os::unix::fs::symlink(
        session.root.join("extra"),
        session.root.join("run/sysdeck-xwayland"),
    )
    .unwrap();
    let output = touch_marker(&session, &[]);
    nothing_ran_and_it_failed(&session, &output, "not a folder");
}

#[test]
fn no_program_and_a_program_that_is_not_there_are_errors() {
    let session = Session::new("none");
    let output = session.command().output().unwrap();
    assert!(!output.status.success());
    assert!(complained(&output).contains("no program to run"));
    let output = session
        .command()
        .arg("/nonexistent/program")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(complained(&output).contains("/nonexistent/program"));
}

#[test]
fn help_and_version_are_said_and_end_well() {
    let session = Session::new("help");
    for flag in ["--help", "-h", "--version", "-V"] {
        let output = session.command().arg(flag).output().unwrap();
        assert!(output.status.success(), "{flag}");
        assert!(said(&output).contains("sysdeck-xwayland-confine"), "{flag}");
    }
    let help = said(&session.command().arg("--help").output().unwrap());
    assert!(help.contains("--folder") && help.contains("--device"));
    let wrong = session.command().arg("--nope").output().unwrap();
    assert_eq!(wrong.status.code(), Some(2));
}

#[test]
fn the_options_stop_at_the_program_and_what_follows_is_its_own() {
    let session = Session::new("verbatim");
    let output = session
        .command()
        .args(["sh", "-c", "printf '%s' \"$1\"", "sh", "--folder"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", complained(&output));
    assert_eq!(said(&output), "--folder");
}
