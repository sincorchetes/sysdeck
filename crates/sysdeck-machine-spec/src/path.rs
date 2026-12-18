//! Host paths and the allow-list model. Pure string functions: nothing here touches the disk.
//!
//! The storage guard that opens paths without following symlinks is the later crate
//! `sysdeck-machine-paths`; this is the rule it applies, so that a profile is refused early.

use crate::error::{PathRefusal, SpecError};
use crate::limits::{MAX_PATH, MAX_PATH_COMPONENT};
use crate::text::is_hidden;
use serde::Deserialize;
use std::fmt;

/// An absolute path or one that starts with `~/`, with no `.`, `..`, empty or hidden parts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct HostPath(String);

impl HostPath {
    pub fn new(text: &str) -> Result<Self, SpecError> {
        let malformed = || SpecError::Path(PathRefusal::Malformed);
        if text.is_empty() || text.len() > MAX_PATH || text.chars().any(is_hidden) {
            return Err(malformed());
        }
        let rest = text
            .strip_prefix("~/")
            .or_else(|| text.strip_prefix('/'))
            .ok_or_else(malformed)?;
        let bad_part = |part: &str| {
            part.is_empty() || part == "." || part == ".." || part.len() > MAX_PATH_COMPONENT
        };
        let root = text == "/";
        if !root && (text.starts_with("~/") && rest.is_empty() || rest.split('/').any(bad_part)) {
            return Err(malformed());
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Expands a leading `~/` with `home`, which must be absolute.
    pub fn resolve(&self, home: &Self) -> Result<Self, SpecError> {
        let Some(rest) = self.0.strip_prefix("~/") else {
            return Ok(self.clone());
        };
        if !home.0.starts_with('/') {
            return Err(SpecError::Path(PathRefusal::Malformed));
        }
        Self::new(&format!("{}/{rest}", home.0.trim_end_matches('/')))
    }

    fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|part| !part.is_empty())
    }

    /// True when `ancestor` is a proper parent, compared by whole components (`/a/bc` is not below `/a/b`).
    pub fn is_below(&self, ancestor: &Self) -> bool {
        let mut mine = self.components();
        let all_match = ancestor.components().all(|part| mine.next() == Some(part));
        all_match && self.components().count() > ancestor.components().count()
    }
}

impl TryFrom<String> for HostPath {
    type Error = SpecError;
    fn try_from(text: String) -> Result<Self, SpecError> {
        Self::new(&text)
    }
}

impl fmt::Display for HostPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// `/`, `/home`, `/etc`, `/var`, `/root` and the home itself are never a source; `/dev`, `/proc`
/// and `/sys` never hold one.
fn refuse_root(path: &HostPath, home: &HostPath) -> Result<(), PathRefusal> {
    let parts: Vec<&str> = path.components().collect();
    match parts.as_slice() {
        [] => Err(PathRefusal::ForbiddenRoot),
        [only] if matches!(*only, "home" | "etc" | "var" | "root") => {
            Err(PathRefusal::ForbiddenRoot)
        }
        [first, ..] if matches!(*first, "dev" | "proc" | "sys") => Err(PathRefusal::DeviceTree),
        _ if path == home => Err(PathRefusal::ForbiddenRoot),
        _ => Ok(()),
    }
}

/// The folders a disk or an installation image may live in: the pool targets, the images folder
/// of the connection and what `config.toml` adds. Built only from entries that are safe folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowList(Vec<HostPath>);

impl AllowList {
    pub fn new(entries: &[HostPath], home: &HostPath) -> Result<Self, SpecError> {
        let mut resolved = Vec::with_capacity(entries.len());
        for entry in entries {
            let entry = entry.resolve(home)?;
            refuse_root(&entry, home).map_err(SpecError::Path)?;
            resolved.push(entry);
        }
        Ok(Self(resolved))
    }

    pub fn entries(&self) -> &[HostPath] {
        &self.0
    }

    /// Whether a disk or image path is strictly inside one allowed folder.
    pub fn permits(&self, path: &HostPath, home: &HostPath) -> Result<(), SpecError> {
        let path = path.resolve(home)?;
        if self.0.iter().any(|entry| path.is_below(entry)) {
            Ok(())
        } else {
            Err(SpecError::Path(PathRefusal::OutsideAllowList))
        }
    }
}

/// A shared folder's source must be a subfolder, never a root.
pub fn check_share_source(path: &HostPath, home: &HostPath) -> Result<(), SpecError> {
    refuse_root(&path.resolve(home)?, home).map_err(SpecError::Path)
}

#[cfg(test)]
#[path = "path_tests.rs"]
mod tests;
