//! Paths, as types that cannot hold the dangerous ones.
//!
//! [`RepoPath`] and [`SourceRoot`] are absolute paths on the machine; [`TreePath`] is a path
//! inside a snapshot. All three refuse: an empty or long path, a NUL or any control character
//! (a newline included), an empty, `.` or `..` component, and a component longer than
//! [`MAX_NAME_BYTES`]. A path is checked once, here, and never again by the callers.

use crate::{
    error::RepoError,
    limits::{MAX_NAME_BYTES, MAX_PATH_BYTES},
    text::is_plain,
};
use std::path::{Path, PathBuf};

fn check_components(text: &str, rest: &str) -> Result<(), RepoError> {
    if text.len() > MAX_PATH_BYTES {
        return Err(RepoError::InvalidInput("path is too long"));
    }
    if !is_plain(text) {
        return Err(RepoError::InvalidInput("path has a control character"));
    }
    if text.contains('\\') {
        return Err(RepoError::InvalidInput("path has a backslash"));
    }
    for name in rest.split('/').filter(|_| !rest.is_empty()) {
        match name {
            "" => return Err(RepoError::InvalidInput("path has an empty component")),
            "." | ".." => return Err(RepoError::InvalidInput("path has a . or .. component")),
            _ if name.len() > MAX_NAME_BYTES => {
                return Err(RepoError::InvalidInput("a name of the path is too long"));
            }
            _ => {}
        }
    }
    Ok(())
}

fn absolute(text: &str) -> Result<&str, RepoError> {
    text.strip_prefix('/')
        .ok_or(RepoError::InvalidInput("path is not absolute"))
}

macro_rules! absolute_path {
    ($(#[$doc:meta])* $name:ident, $allow_root:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn new(text: &str) -> Result<Self, RepoError> {
                let rest = absolute(text)?;
                if rest.is_empty() && !$allow_root {
                    return Err(RepoError::InvalidInput("path is the root"));
                }
                check_components(text, rest)?;
                Ok(Self(text.to_owned()))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }

            pub fn to_path_buf(&self) -> PathBuf {
                PathBuf::from(&self.0)
            }

            pub fn as_path(&self) -> &Path {
                Path::new(&self.0)
            }
        }
    };
}

absolute_path!(
    /// The folder of a repository: absolute, and never `/`.
    RepoPath,
    false
);
absolute_path!(
    /// The folder a backup reads, or the path it is stored under: absolute.
    SourceRoot,
    true
);

impl SourceRoot {
    /// Where this folder is inside a snapshot (a source `/etc` is the folder `etc`).
    pub fn in_snapshot(&self) -> TreePath {
        TreePath(self.0.trim_start_matches('/').to_owned())
    }
}

/// A path inside a snapshot, with no leading slash; the empty path is the root.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct TreePath(String);

impl TreePath {
    /// Accepts `a/b` and `/a/b`.
    pub fn new(text: &str) -> Result<Self, RepoError> {
        let rest = text.strip_prefix('/').unwrap_or(text);
        check_components(text, rest)?;
        Ok(Self(rest.to_owned()))
    }

    pub fn root() -> Self {
        Self::default()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// This path and one more name (which must itself be a plain single component).
    pub fn join(&self, name: &str) -> Result<Self, RepoError> {
        if name.is_empty() || name.contains('/') {
            return Err(RepoError::InvalidInput("a name is empty or has a slash"));
        }
        let joined = if self.0.is_empty() {
            name.to_owned()
        } else {
            format!("{}/{name}", self.0)
        };
        Self::new(&joined)
    }

    /// Whether `name` can be the one name of an entry that this type could address again. The
    /// listings leave out the others (a name with a control character, `\`, `/` or `..`).
    pub fn is_addressable(name: &str) -> bool {
        Self::root().join(name).is_ok()
    }

    /// The names of the path, from the top.
    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|n| !n.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTILE: [&str; 9] = [
        "",
        "relative/path",
        "/a/../b",
        "/a/./b",
        "/a//b",
        "/a\nb",
        "/a\0b",
        "/a\\b",
        "/a/b/",
    ];

    #[test]
    fn hostile_absolute_paths_are_refused() {
        for text in HOSTILE {
            assert!(RepoPath::new(text).is_err(), "{text:?}");
            assert!(SourceRoot::new(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn the_root_is_a_source_but_never_a_repository() {
        assert!(SourceRoot::new("/").is_ok());
        assert_eq!(
            RepoPath::new("/"),
            Err(RepoError::InvalidInput("path is the root"))
        );
    }

    #[test]
    fn length_bounds_are_exact() {
        let name = "a".repeat(MAX_NAME_BYTES);
        assert!(SourceRoot::new(&format!("/{name}")).is_ok());
        assert!(SourceRoot::new(&format!("/{name}a")).is_err());
        let ok = format!("/{}", "a/".repeat(MAX_PATH_BYTES / 2 - 1) + "a");
        assert_eq!(ok.len(), MAX_PATH_BYTES);
        assert!(SourceRoot::new(&ok).is_ok());
        assert!(SourceRoot::new(&format!("{ok}b")).is_err());
    }

    #[test]
    fn tree_paths_take_both_forms_and_refuse_the_same_things() {
        assert_eq!(
            TreePath::new("/a/b").unwrap(),
            TreePath::new("a/b").unwrap()
        );
        assert_eq!(TreePath::new("").unwrap(), TreePath::root());
        for text in ["a/../b", "a//b", "a\nb", "a\0", "a/./b", "a\\b", "a/"] {
            assert!(TreePath::new(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn only_plain_single_names_are_addressable() {
        assert!(TreePath::is_addressable("report ñ.txt"));
        for name in [
            "",
            ".",
            "..",
            "a/b",
            "a\nb",
            "a\\nb",
            "a\0b",
            &"n".repeat(256),
        ] {
            assert!(!TreePath::is_addressable(name), "{name:?}");
        }
    }

    #[test]
    fn join_adds_one_plain_name() {
        let base = TreePath::new("a").unwrap();
        assert_eq!(base.join("b").unwrap().as_str(), "a/b");
        assert_eq!(TreePath::root().join("b").unwrap().as_str(), "b");
        assert!(base.join("b/c").is_err());
        assert!(base.join("..").is_err());
        assert_eq!(
            base.join("b").unwrap().components().collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    #[test]
    fn a_source_is_found_in_a_snapshot_without_its_slash() {
        let root = SourceRoot::new("/etc/nixos").unwrap();
        assert_eq!(root.in_snapshot().as_str(), "etc/nixos");
        assert_eq!(
            SourceRoot::new("/").unwrap().in_snapshot(),
            TreePath::root()
        );
        assert_eq!(root.as_path(), Path::new("/etc/nixos"));
        assert_eq!(root.to_path_buf(), PathBuf::from("/etc/nixos"));
    }
}
