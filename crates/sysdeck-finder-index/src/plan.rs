//! Where the pass reads and where it writes, from the environment of the user and nothing else.
//! Both are absolute paths: a relative one would mean whatever the program was started in.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

/// Under the state of the user: `$XDG_STATE_HOME/sysdeck/finder`.
const FOLDER_UNDER_STATE: [&str; 2] = ["sysdeck", "finder"];
/// The state of the user when `$XDG_STATE_HOME` says nothing: `~/.local/state`.
const STATE_UNDER_HOME: [&str; 2] = [".local", "state"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Where the pass reads: the home of the user.
    pub home: PathBuf,
    /// Where the index is: the only place that the program can write.
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// `$HOME` is not there, or is empty, or is not an absolute path.
    NoHome,
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoHome => {
                f.write_str("HOME is not an absolute path: there is no home to look at")
            }
        }
    }
}

impl std::error::Error for PlanError {}

/// The home and the folder of the index. `$XDG_STATE_HOME` counts only if it is an absolute path,
/// as the specification says; otherwise the state is `~/.local/state`.
pub fn plan(state_home: Option<OsString>, home: Option<OsString>) -> Result<Plan, PlanError> {
    let home = absolute(home).ok_or(PlanError::NoHome)?;
    let state = absolute(state_home).unwrap_or_else(|| {
        STATE_UNDER_HOME
            .iter()
            .fold(home.clone(), |p, part| p.join(part))
    });
    let folder = FOLDER_UNDER_STATE
        .iter()
        .fold(state, |path, part| path.join(part));
    Ok(Plan { home, folder })
}

fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

#[cfg(test)]
mod tests;
