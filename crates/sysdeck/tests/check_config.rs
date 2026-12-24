//! `sysdeck --check-config FILE` as a program: the exit code and the lines, with no screen.

use std::{fs, path::PathBuf, process::Command};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("sysdeck-check-it-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, text: &str) -> PathBuf {
        let path = self.0.join("config.toml");
        fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn check(arguments: &[&std::ffi::OsStr]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_sysdeck"))
        .args(arguments)
        .output()
        .unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn a_good_file_exits_zero_without_starting_the_screen() {
    let scratch = Scratch::new("good");
    let path = scratch.file("profile = \"nord\"\n[terminal]\nscrollback = 500\n");
    let (code, out, err) = check(&["--check-config".as_ref(), path.as_os_str()]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.ends_with("config.toml: ok\n"), "{out}");
}

#[test]
fn a_value_that_would_be_dropped_exits_non_zero() {
    let scratch = Scratch::new("bad");
    let path = scratch.file("disabled = [\"settings\"]\ncolour = 1\n");
    let (code, out, err) = check(&["--check-config".as_ref(), path.as_os_str()]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.contains("`disabled`: 1 of 1"), "{err}");
    assert!(err.contains("`colour`"), "{err}");
}

#[test]
fn a_missing_file_or_a_missing_argument_is_not_ok() {
    let (code, _, err) = check(&[
        "--check-config".as_ref(),
        "/nonexistent/config.toml".as_ref(),
    ]);
    assert_eq!(code, Some(1));
    assert!(err.contains("no such file"), "{err}");
    let (code, _, err) = check(&["--check-config".as_ref()]);
    assert_eq!(code, Some(2));
    assert!(err.contains("--check-config"), "{err}");
    assert!(err.contains("sysdeck --help"), "{err}");
}
