//! A package repository that sysdeck adds: what may be asked, and the exact files that are
//! written for it. Whoever controls a repository can end up as root, so nothing of a caller is
//! written as it came: each value has to be plain, the files are built here, the signatures of
//! packages are always checked and the key is written again from what was understood of it
//! ([`key`]). The service and the panel share these rules, so they cannot drift apart.

use std::fmt;

pub mod apt;
pub mod edit;
pub mod key;

pub use key::{Key, KeyError};

/// Every file and repository id of sysdeck starts with this.
pub const PREFIX: &str = "sysdeck-";
const MAX_NAME: usize = 40;
const MAX_URL: usize = 300;
const MAX_SUITE: usize = 64;
const MAX_COMPONENTS: usize = 8;

/// The kind of package manager, which says what a repository file looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Dnf,
    Apt,
}

impl Family {
    /// From the text of `os-release`. `None` where sysdeck does not add repositories: other
    /// package managers and declarative systems.
    pub fn of_os_release(text: &str) -> Option<Self> {
        let ids: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("ID=").or_else(|| l.strip_prefix("ID_LIKE=")))
            .flat_map(|v| v.trim_matches(['"', '\'']).split_whitespace())
            .collect();
        let any = |wanted: &[&str]| ids.iter().any(|id| wanted.contains(id));
        if any(&["nixos"]) {
            None
        } else if any(&["fedora", "rhel", "centos"]) {
            Some(Self::Dnf)
        } else if any(&["debian", "ubuntu"]) {
            Some(Self::Apt)
        } else {
            None
        }
    }

    /// The folder of repository files and the folder of keys, from the root of the system.
    pub fn folders(self) -> (&'static str, &'static str) {
        match self {
            Self::Dnf => ("etc/yum.repos.d", "etc/pki/rpm-gpg"),
            Self::Apt => ("etc/apt/sources.list.d", "etc/apt/keyrings"),
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Dnf => "repo",
            Self::Apt => "sources",
        }
    }

    /// Where the repository file and the key of `name` go, from the root of the system.
    pub fn paths(self, name: &Name) -> (String, String) {
        let (repos, keys) = self.folders();
        let id = name.id();
        (
            format!("{repos}/{id}.{}", self.extension()),
            format!("{keys}/{id}.asc"),
        )
    }
}

/// Why something cannot be a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Name,
    Url,
    Suite,
    Components,
    /// A key that cannot be changed.
    Key,
    /// A value that is not one plain line.
    Value,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Name => {
                "the name is 1 to 40 lowercase letters, digits or '-', not starting with '-'"
            }
            Self::Url => "the address is a plain https URL with no user, query or spaces",
            Self::Suite => "apt needs a suite of plain letters, digits, '.', '-', '_' or '/'",
            Self::Key => "this key cannot be changed",
            Self::Value => "the value is one line of up to 500 characters",
            Self::Components => {
                "apt needs 1 to 8 plain components, or none for a suite ending in '/'"
            }
        })
    }
}

impl std::error::Error for Refusal {}

fn only(text: &str, extra: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

/// The name of a repository of sysdeck, which is also part of its file names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name(String);

impl Name {
    pub fn parse(text: &str) -> Result<Self, Refusal> {
        let plain = !text.is_empty()
            && text.len() <= MAX_NAME
            && !text.starts_with('-')
            && text
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        plain.then(|| Self(text.to_owned())).ok_or(Refusal::Name)
    }

    /// The id of the repository, and the stem of its files.
    pub fn id(&self) -> String {
        format!("{PREFIX}{}", self.0)
    }
}

/// An `https` address with nothing that a repository file could read as something else.
/// `$` is only for dnf's variables, such as `$releasever`.
fn check_url(url: &str, family: Family) -> Result<(), Refusal> {
    let extra = match family {
        Family::Dnf => "-._~/:%+=$",
        Family::Apt => "-._~/:%+=",
    };
    let host = url.strip_prefix("https://").ok_or(Refusal::Url)?;
    let host = host.split('/').next().unwrap_or_default();
    let named = host.starts_with(|c: char| c.is_ascii_alphanumeric()) && only(host, "-.:");
    (url.len() <= MAX_URL && named && only(url, extra))
        .then_some(())
        .ok_or(Refusal::Url)
}

fn word(text: &str, extra: &str) -> bool {
    text.len() <= MAX_SUITE
        && text.starts_with(|c: char| c.is_ascii_alphanumeric())
        && only(text, extra)
}

/// A repository that has passed every check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    pub family: Family,
    pub name: Name,
    url: String,
    suite: String,
    components: Vec<String>,
    /// Whether the index of a dnf repository must be signed too (apt always requires it).
    signed_metadata: bool,
}

impl Repository {
    pub fn new(
        family: Family,
        name: &str,
        url: &str,
        suite: &str,
        components: &[String],
        signed_metadata: bool,
    ) -> Result<Self, Refusal> {
        let name = Name::parse(name)?;
        check_url(url, family)?;
        match family {
            Family::Dnf => {
                if !suite.is_empty() {
                    return Err(Refusal::Suite);
                }
                if !components.is_empty() {
                    return Err(Refusal::Components);
                }
            }
            Family::Apt => {
                if !word(suite, ".-_/") {
                    return Err(Refusal::Suite);
                }
                // A suite ending in '/' is a flat repository, which has no components.
                let flat = suite.ends_with('/');
                let fits = components.len() <= MAX_COMPONENTS
                    && components.is_empty() == flat
                    && components.iter().all(|c| word(c, ".-_"));
                if !fits {
                    return Err(Refusal::Components);
                }
            }
        }
        Ok(Self {
            family,
            name,
            url: url.to_owned(),
            suite: suite.to_owned(),
            components: components.to_vec(),
            signed_metadata,
        })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    /// The text of the repository file.
    pub fn file(&self) -> String {
        let id = self.name.id();
        let key = format!("/{}", self.family.paths(&self.name).1);
        let url = &self.url;
        let header = "# Added by sysdeck.\n";
        match self.family {
            Family::Dnf => format!(
                "{header}[{id}]\nname={id}\nbaseurl={url}\nenabled=1\ngpgcheck=1\n\
                 repo_gpgcheck={}\ngpgkey=file://{key}\nsslverify=1\n",
                u8::from(self.signed_metadata)
            ),
            Family::Apt => {
                let mut text = format!("{header}Types: deb\nURIs: {url}\nSuites: {}\n", self.suite);
                if !self.components.is_empty() {
                    text.push_str(&format!("Components: {}\n", self.components.join(" ")));
                }
                text.push_str(&format!("Signed-By: {key}\n"));
                text
            }
        }
    }
}

#[cfg(test)]
mod tests;
