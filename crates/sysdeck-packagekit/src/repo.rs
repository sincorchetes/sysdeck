//! A repository as PackageKit tells it, and what the daemon can do with repositories. A
//! repository is written by others, so its texts are cleaned and bounded like any other.

use crate::model::{Daemon, MAX_SUMMARY, clean};

/// Longest id of a repository, and most repositories kept.
pub const MAX_REPO_ID: usize = 200;
pub const MAX_REPOS: usize = 2_000;

/// `PkRoleEnum`: the roles of the daemon are a set of bits, at the position of each number.
const ROLE_REPO_LIST: u64 = 1 << 6;
const ROLE_REPO_ENABLE: u64 = 1 << 15;
const ROLE_REPO_REMOVE: u64 = 1 << 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    /// What names it to PackageKit, exactly as it said it.
    pub id: String,
    pub description: String,
    pub enabled: bool,
}

/// Whether a text can name a repository: some, short, and with no control characters.
pub fn is_repo_id(text: &str) -> bool {
    !text.is_empty() && text.chars().count() <= MAX_REPO_ID && !text.chars().any(char::is_control)
}

impl Repo {
    /// A repository, if its id can name one.
    pub fn parse(id: &str, description: &str, enabled: bool) -> Option<Self> {
        is_repo_id(id).then(|| Self {
            id: id.to_owned(),
            description: clean(description, MAX_SUMMARY, false),
            enabled,
        })
    }
}

impl Daemon {
    /// pacman (Arch and its derivatives) supports no partial upgrade: all of it, or none.
    pub fn whole_upgrades_only(&self) -> bool {
        self.backend == "alpm"
    }

    pub fn lists_repos(&self) -> bool {
        self.roles & ROLE_REPO_LIST != 0
    }

    pub fn enables_repos(&self) -> bool {
        self.roles & ROLE_REPO_ENABLE != 0
    }

    pub fn removes_repos(&self) -> bool {
        self.roles & ROLE_REPO_REMOVE != 0
    }
}

#[cfg(test)]
mod tests;
