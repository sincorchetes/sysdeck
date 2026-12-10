//! The sessions the login offers: the desktop entries of `wayland-sessions`, read only from places
//! that can be trusted (see [`Trust`]).
//!
//! The files are read as untrusted: how many, how long and what is in them is bounded, and an
//! entry that is not understood is left out, never a failure. X11 sessions (`xsessions`) are not
//! offered: nothing of ours starts an X server for them.

mod desktop;
mod trust;

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub use trust::{Distrust, Trust, Why};

use crate::protocol::{SessionInfo, valid_session_id};

/// The longest desktop entry read, in bytes.
const MAX_FILE: u64 = 16 * 1024;
/// The most files looked at in a folder, and the most sessions offered.
const MAX_FILES: usize = 128;
const MAX_SESSIONS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// The name of the file without `.desktop`; see [`valid_session_id`].
    pub id: String,
    /// What the user reads, in the language asked for when the entry has it.
    pub name: String,
    pub command: Vec<String>,
    /// `DesktopNames`, which programs read as `XDG_CURRENT_DESKTOP`.
    pub desktops: Vec<String>,
}

impl Session {
    /// What the session is told about its environment.
    pub fn env(&self) -> Vec<String> {
        let mut env = vec![
            "XDG_SESSION_TYPE=wayland".to_owned(),
            format!("XDG_SESSION_DESKTOP={}", self.id),
        ];
        if !self.desktops.is_empty() {
            env.push(format!("XDG_CURRENT_DESKTOP={}", self.desktops.join(":")));
        }
        env
    }

    /// What the greeter is told: how to choose it and what to show, never the command.
    pub fn info(&self) -> SessionInfo {
        SessionInfo {
            id: self.id.clone(),
            name: self.name.clone(),
        }
    }
}

/// The sessions found, and what was left out because the place could not be trusted.
#[derive(Debug, Default)]
pub struct Catalog {
    sessions: Vec<Session>,
    rejected: Vec<Distrust>,
}

impl Catalog {
    /// The sessions in `dirs`, by name. When two folders have one of the same file name the first
    /// wins, as it does for the system's data folders. A folder or a file that `trust` does not
    /// accept is left out and listed in [`Catalog::rejected`] so it can be logged; a folder that
    /// is not there is the usual case and is not.
    pub fn load(dirs: &[PathBuf], locale: &str, trust: &Trust) -> Self {
        let mut catalog = Self::default();
        for dir in dirs {
            match trust.check_dir(dir) {
                Ok(real) => catalog.add_folder(&real, locale, trust),
                Err(distrust) if distrust.why == Why::Unreadable => {}
                Err(distrust) => catalog.rejected.push(distrust),
            }
        }
        catalog.sessions.sort_by_key(|s| s.name.to_lowercase());
        catalog
    }

    pub fn sessions(&self) -> &[Session] {
        &self.sessions
    }

    pub fn rejected(&self) -> &[Distrust] {
        &self.rejected
    }

    /// The session the greeter asked for by id, if it is one of ours.
    pub fn find(&self, id: &str) -> Option<&Session> {
        self.sessions.iter().find(|session| session.id == id)
    }

    /// The list the greeter is sent.
    pub fn infos(&self) -> Vec<SessionInfo> {
        self.sessions.iter().map(Session::info).collect()
    }

    fn add_folder(&mut self, dir: &Path, locale: &str, trust: &Trust) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "desktop"))
            .collect();
        paths.sort();
        for path in paths.iter().take(MAX_FILES) {
            let Some(id) = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .filter(|id| valid_session_id(id))
            else {
                continue;
            };
            if self.sessions.len() >= MAX_SESSIONS || self.find(id).is_some() {
                continue;
            }
            let file = match trust.open_file(path) {
                Ok(file) => file,
                Err(distrust) => {
                    self.rejected.push(distrust);
                    continue;
                }
            };
            let mut text = String::new();
            if file.take(MAX_FILE).read_to_string(&mut text).is_err() {
                continue;
            }
            self.sessions
                .extend(desktop::parse(id, &text, locale, &runs));
        }
    }
}

/// Where the sessions are by default: the data folders the system names and the one of NixOS.
pub fn default_dirs() -> Vec<PathBuf> {
    dirs_in(std::env::var("XDG_DATA_DIRS").ok())
}

/// [`default_dirs`] for what `XDG_DATA_DIRS` holds.
fn dirs_in(data_dirs: Option<String>) -> Vec<PathBuf> {
    let data = data_dirs
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    data.split(':')
        .chain(["/run/current-system/sw/share"])
        .filter(|dir| dir.starts_with('/'))
        .map(|dir| Path::new(dir).join("wayland-sessions"))
        .collect()
}

/// Whether `program` can be started: a path to a file, or a name found in `$PATH`.
fn runs(program: &str) -> bool {
    if program.contains('/') {
        return Path::new(program).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

#[cfg(test)]
mod tests;
