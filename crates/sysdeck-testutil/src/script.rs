//! A program of a test, written so that it can be run at once.
//!
//! A test that writes a script and runs it fails now and then with "Text file busy" (`ETXTBSY`)
//! when it is one of many in a binary: while the test has the file open to write it, another
//! thread starts a program of its own, and the child of that `fork` has the file open for
//! writing too, until its `exec`. The kernel runs no file that somebody may still write to.
//! Closing the file in the test does not help: the copy is the child's.
//!
//! So the file is written by **another process**. This one never has it open for writing, and
//! there is nothing for a `fork` of another thread to take with it.

use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

/// Writes `text` to `path` and makes it a program that anybody may run.
///
/// # Panics
/// If it cannot be written: a test has nothing to do without its program.
pub fn write_executable(path: &Path, text: &str) {
    let mut writer = Command::new("sh")
        .args(["-c", r#"cat > "$0" && chmod 755 "$0""#])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("sh could not be run");
    let mut input = writer
        .stdin
        .take()
        .expect("the input was asked to be a pipe");
    input
        .write_all(text.as_bytes())
        .expect("the text of the program could not be sent");
    drop(input);
    let status = writer.wait().expect("sh could not be waited for");
    assert!(status.success(), "{} was not written", path.display());
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt, process::Command, thread};

    use super::write_executable;
    use crate::TempDir;

    #[test]
    fn the_program_has_the_text_it_was_given_and_can_be_run() {
        let folder = TempDir::new("script");
        let path = folder.path().join("program");

        write_executable(&path, "#!/bin/sh\necho \"it's $1\"\n");

        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text, "#!/bin/sh\necho \"it's $1\"\n");
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        let said = Command::new(&path).arg("here").output().unwrap();
        assert_eq!(String::from_utf8_lossy(&said.stdout), "it's here\n");
    }

    /// The reason this exists: many threads that each write a program and run it at once.
    #[test]
    fn programs_written_and_run_by_many_threads_at_once_are_never_busy() {
        let folder = TempDir::new("busy");
        thread::scope(|scope| {
            for thread in 0..8 {
                let folder = folder.path();
                scope.spawn(move || {
                    for round in 0..40 {
                        let path = folder.join(format!("program-{thread}-{round}"));
                        write_executable(&path, "#!/bin/sh\nexit 0\n");
                        let status = Command::new(&path).status();
                        let ran = status.as_ref().is_ok_and(|status| status.success());
                        assert!(ran, "{status:?}");
                    }
                });
            }
        });
    }
}
