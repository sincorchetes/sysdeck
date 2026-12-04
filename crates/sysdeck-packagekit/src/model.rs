//! What PackageKit says, in terms the panels can use. The numbers are those of PackageKit's own
//! enumerations (`PkInfoEnum`, `PkExitEnum`, `PkRestartEnum`...), checked against the daemon of
//! PackageKit 1.4 itself in the tests.
//!
//! Everything here comes from a package manager's repositories, which are written by others, so
//! every text is cleaned of control characters and cut, and every count is bounded, before it is
//! kept.

use std::fmt;

/// Most packages kept from one answer: a system has a few thousand installed.
pub const MAX_PACKAGES: usize = 50_000;
/// Longest summary, and the longest text of a description or an update, in characters.
pub const MAX_SUMMARY: usize = 200;
pub const MAX_LONG: usize = 8_000;
/// Longest part of a package id, and longest URL kept, and most URLs of a kind.
pub const MAX_PART: usize = 128;
pub const MAX_URL: usize = 300;
pub const MAX_URLS: usize = 16;

/// A text from PackageKit: control characters replaced (a line break becomes a space unless
/// `lines` keeps it), and at most `most` characters.
pub fn clean(text: &str, most: usize, lines: bool) -> String {
    text.chars()
        .take(most)
        .map(|c| match c {
            '\n' if lines => '\n',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect()
}

/// What a package is, or what is being done to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Info {
    Unknown,
    Installed,
    Available,
    /// An update of low importance.
    Low,
    Enhancement,
    Normal,
    Bugfix,
    Important,
    Security,
    Blocked,
    Downloading,
    Updating,
    Installing,
    Removing,
    Cleanup,
    Obsoleting,
    Reinstalling,
    Downgrading,
    Critical,
    /// In a simulation: it would be installed, removed, made obsolete or downgraded.
    Install,
    Remove,
    Obsolete,
    Downgrade,
    Other(u32),
}

impl Info {
    /// The number PackageKit uses for each.
    pub fn of(number: u32) -> Self {
        match number {
            0 => Self::Unknown,
            1 => Self::Installed,
            2 => Self::Available,
            3 => Self::Low,
            4 => Self::Enhancement,
            5 => Self::Normal,
            6 => Self::Bugfix,
            7 => Self::Important,
            8 => Self::Security,
            9 => Self::Blocked,
            10 => Self::Downloading,
            11 => Self::Updating,
            12 => Self::Installing,
            13 => Self::Removing,
            14 => Self::Cleanup,
            15 => Self::Obsoleting,
            19 => Self::Reinstalling,
            20 => Self::Downgrading,
            26 => Self::Critical,
            27 => Self::Install,
            28 => Self::Remove,
            29 => Self::Obsolete,
            30 => Self::Downgrade,
            other => Self::Other(other),
        }
    }

    /// How much an update matters: higher is more urgent. Zero is not an update.
    pub fn urgency(self) -> u8 {
        match self {
            Self::Critical => 7,
            Self::Security => 6,
            Self::Important => 5,
            Self::Bugfix => 4,
            Self::Normal => 3,
            Self::Enhancement => 2,
            Self::Low => 1,
            _ => 0,
        }
    }
}

/// A package by its id: `name;version;arch;data`, where `data` is where it comes from
/// (`installed` for what is installed).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PackageId(String);

impl PackageId {
    /// An id, if it has the four parts and each is plain.
    pub fn parse(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.split(';').collect();
        let plain =
            |p: &&str| p.len() <= MAX_PART && !p.chars().any(|c| c.is_control() || c == ' ');
        (parts.len() == 4 && !parts[0].is_empty() && parts.iter().all(plain))
            .then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn part(&self, at: usize) -> &str {
        self.0.split(';').nth(at).unwrap_or("")
    }

    pub fn name(&self) -> &str {
        self.part(0)
    }

    pub fn version(&self) -> &str {
        self.part(1)
    }

    pub fn arch(&self) -> &str {
        self.part(2)
    }

    /// Where it comes from.
    pub fn source(&self) -> &str {
        self.part(3)
    }
}

impl fmt::Display for PackageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub info: Info,
    pub id: PackageId,
    pub summary: String,
}

/// What PackageKit says about a package, for the detail.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details {
    pub summary: String,
    pub description: String,
    pub license: String,
    pub url: String,
    /// Installed size, in bytes.
    pub size: u64,
}

/// Whether using an update needs a restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Restart {
    #[default]
    None,
    Application,
    Session,
    System,
}

impl Restart {
    pub fn of(number: u32) -> Self {
        match number {
            2 => Self::Application,
            3 | 5 => Self::Session,
            4 | 6 => Self::System,
            _ => Self::None,
        }
    }
}

/// What an update is about.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateDetail {
    pub id: Option<PackageId>,
    pub text: String,
    pub changelog: String,
    pub restart: Restart,
    pub issued: String,
    pub updated: String,
    pub cves: Vec<String>,
    pub bugs: Vec<String>,
}

/// How a transaction ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Success,
    Failed,
    Cancelled,
    /// Nothing signs it, and only trusted packages were allowed.
    NeedUntrusted,
    /// It needs a key, a license or a medium that cannot be given from here.
    NeedsSomethingElse,
    Other(u32),
}

impl Exit {
    pub fn of(number: u32) -> Self {
        match number {
            1 => Self::Success,
            2 => Self::Failed,
            3 | 6 | 9 => Self::Cancelled,
            4 | 5 | 7 | 10 => Self::NeedsSomethingElse,
            8 => Self::NeedUntrusted,
            other => Self::Other(other),
        }
    }
}

/// How far a transaction has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub status: Status,
    /// 0 to 100, or `None` when PackageKit does not know (it says 101).
    pub percent: Option<u8>,
}

/// What a transaction is doing, as PackageKit says: the ones people can tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Querying,
    Refreshing,
    Downloading,
    Installing,
    Removing,
    Updating,
    Checking,
    Committing,
    WaitingForAuthorization,
    Finished,
    Other,
}

impl Status {
    pub fn of(number: u32) -> Self {
        match number {
            1 | 2 | 30 => Self::Waiting,
            3 | 4 | 5 | 13 | 27 | 28 | 29 => Self::Querying,
            7 => Self::Refreshing,
            8 | 20 | 21 | 22 | 23 | 24 | 25 => Self::Downloading,
            9 => Self::Installing,
            6 => Self::Removing,
            10 => Self::Updating,
            14 | 15 => Self::Checking,
            16 => Self::Committing,
            31 => Self::WaitingForAuthorization,
            18 => Self::Finished,
            _ => Self::Other,
        }
    }
}

/// What the daemon is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Daemon {
    pub backend: String,
    pub distro: String,
    pub version: String,
    /// Another program holds the package manager.
    pub locked: bool,
    /// 0 unknown, 1 offline, 2 online, 3 wired, 4 wifi, 5 mobile.
    pub network: u32,
    /// What it can do, as a set of bits (see [`crate::repo`]).
    pub roles: u64,
}

#[cfg(test)]
mod tests;
