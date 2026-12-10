//! The environment of a session, built from nothing: what PAM built, what the catalog says of the
//! session and who the user is. Nothing of the environment of the worker and **nothing from the
//! greeter** goes in (requirement 8 of `docs/design/login-audit.md`).

use std::{collections::BTreeMap, os::unix::ffi::OsStrExt};

use sysdeck_entry::catalog::Session;
use sysdeck_pam::{EnvVar, UserName};

use crate::Account;

/// For a session that PAM gave no `PATH`: the usual folders, and the one of NixOS.
const DEFAULT_PATH: &str = "/usr/local/bin:/usr/bin:/bin:/run/current-system/sw/bin";
const DEFAULT_SHELL: &str = "/bin/sh";

#[derive(Debug, PartialEq, Eq)]
pub struct Environment(BTreeMap<String, Vec<u8>>);

impl Environment {
    /// Each layer wins over the one before: a default `PATH`, what PAM built, the kind of the
    /// session, and who the user is.
    pub fn new(user: &UserName, account: &Account, session: &Session, pam: &[EnvVar]) -> Self {
        let mut vars = BTreeMap::new();
        let mut set = |name: &str, value: &[u8]| {
            vars.insert(name.to_owned(), value.to_vec());
        };
        set("PATH", DEFAULT_PATH.as_bytes());
        for var in pam {
            set(var.name.as_str(), &var.value);
        }
        for entry in session.env() {
            if let Some((name, value)) = entry.split_once('=') {
                set(name, value.as_bytes());
            }
        }
        let shell = match account.shell.as_os_str() {
            empty if empty.is_empty() => DEFAULT_SHELL.as_ref(),
            shell => shell,
        };
        set("HOME", account.home.as_os_str().as_bytes());
        set("SHELL", shell.as_bytes());
        set("USER", user.as_str().as_bytes());
        set("LOGNAME", user.as_str().as_bytes());
        Self(vars)
    }

    /// As `sysdeck-session-exec` reads it on its input: `NAME=value`, each ended by a NUL.
    pub fn input(&self) -> Vec<u8> {
        let mut input = Vec::new();
        for (name, value) in &self.0 {
            input.extend_from_slice(name.as_bytes());
            input.push(b'=');
            input.extend_from_slice(value);
            input.push(0);
        }
        input
    }
}

#[cfg(test)]
mod tests;
