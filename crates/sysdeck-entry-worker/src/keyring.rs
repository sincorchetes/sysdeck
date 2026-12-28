//! Handing the password of the login to the helper that gives it to the keyring of the user
//! (`docs/design/keyring.md`, "Stage 6"), when the administrator turned that on.
//!
//! The helper is started **as the user through `sysdeck-session-exec`**, the program that drops
//! privileges for the session, with `--keep-input`: its input carries the environment of the
//! session, an empty entry that ends it, and then the password, which `sysdeck-session-exec` never
//! reads. So the password is never an argument, a variable or a file. It is written by a thread
//! of its own, which then waits for the helper so that no process is left behind, and the worker
//! does not wait for any of it: this must never hold up a login.

use std::{
    fs, io,
    io::Write,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

use sysdeck_pam::{Secret, UserName};

use crate::Environment;

/// Where the administrator says that the keyring may be opened with the password of the login.
pub const SWITCH: &str = "/etc/sysdeck/keyring-login";

/// Whether the switch is on: a regular file (not a link), owned by `owner` (root), that nobody
/// else can write. A file that anyone could create or change is not the administrator's word.
pub fn enabled(switch: &Path, owner: u32) -> bool {
    fs::symlink_metadata(switch)
        .is_ok_and(|meta| meta.is_file() && meta.uid() == owner && meta.mode() & 0o022 == 0)
}

pub trait HandOver {
    /// Starts the helper for `user` with `password` on its input, and returns at once.
    fn give(
        &mut self,
        user: &UserName,
        environment: &Environment,
        password: Secret,
    ) -> io::Result<()>;
}

pub struct KeyringLogin {
    /// `sysdeck-session-exec`, by its full path.
    exec: PathBuf,
    /// `sysdeck-keyring-login`, by its full path.
    helper: PathBuf,
}

impl KeyringLogin {
    pub fn new(exec: impl Into<PathBuf>, helper: impl Into<PathBuf>) -> Self {
        Self {
            exec: exec.into(),
            helper: helper.into(),
        }
    }
}

impl HandOver for KeyringLogin {
    fn give(
        &mut self,
        user: &UserName,
        environment: &Environment,
        password: Secret,
    ) -> io::Result<()> {
        // As the session is started: nothing in the environment of this program, which runs as
        // root, and the environment of the session on the input.
        let mut child = Command::new(&self.exec)
            .arg("--keep-input")
            .arg(user.as_str())
            .arg(&self.helper)
            .env_clear()
            .stdin(Stdio::piped())
            .spawn()?;
        let Some(mut input) = child.stdin.take() else {
            // It was asked to be a pipe: a helper with none is not given anything, and is not left.
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("the helper has no input"));
        };
        let environment = environment.input();
        thread::spawn(move || {
            // The terminator is one more NUL: an empty entry. A helper that is gone makes the write
            // fail, and the password goes with `password`, wiped, either way.
            let _ = input
                .write_all(&environment)
                .and_then(|()| input.write_all(&[0]))
                .and_then(|()| input.write_all(password.as_bytes()));
            drop(input);
            drop(password);
            let _ = child.wait();
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests;
