//! What one backup reads: a folder, the patterns that leave things out, and nothing else.

use crate::{
    error::RepoError,
    limits::{MAX_EXCLUDES, MAX_PATTERN_BYTES},
    path::SourceRoot,
    text::is_plain,
};

/// A pattern of what to leave out (gitignore-style glob, matched under the root).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern(String);

impl Pattern {
    /// One to [`MAX_PATTERN_BYTES`] bytes, no control character. A leading `!` is refused: it
    /// would turn an exclusion into an inclusion.
    pub fn new(text: &str) -> Result<Self, RepoError> {
        if text.is_empty() || text.len() > MAX_PATTERN_BYTES {
            return Err(RepoError::InvalidInput("pattern is empty or too long"));
        }
        if !is_plain(text) {
            return Err(RepoError::InvalidInput("pattern has a control character"));
        }
        if text.starts_with('!') {
            return Err(RepoError::InvalidInput("pattern starts with !"));
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One backup: read `root`, leave out the `excludes`, store the paths as `stored_as` when
/// given (a snapshot mounted under `/run/sysdeck-backup/<run>` is stored as `/etc`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupSpec {
    root: SourceRoot,
    stored_as: Option<SourceRoot>,
    excludes: Vec<Pattern>,
    one_file_system: bool,
}

impl BackupSpec {
    pub fn new(root: SourceRoot) -> Self {
        Self {
            root,
            stored_as: None,
            excludes: Vec::new(),
            one_file_system: true,
        }
    }

    pub fn stored_as(mut self, path: SourceRoot) -> Self {
        self.stored_as = Some(path);
        self
    }

    /// Adds a pattern; the [`MAX_EXCLUDES`]th is the last.
    pub fn exclude(mut self, pattern: Pattern) -> Result<Self, RepoError> {
        if self.excludes.len() >= MAX_EXCLUDES {
            return Err(RepoError::TooMany);
        }
        self.excludes.push(pattern);
        Ok(self)
    }

    /// Whether to stay on the file system of the root (the default) or cross into mounts.
    pub fn across_file_systems(mut self) -> Self {
        self.one_file_system = false;
        self
    }

    pub fn root(&self) -> &SourceRoot {
        &self.root
    }

    pub fn excludes(&self) -> &[Pattern] {
        &self.excludes
    }

    pub fn one_file_system(&self) -> bool {
        self.one_file_system
    }

    /// The path the snapshot records for the root.
    pub fn recorded_path(&self) -> &SourceRoot {
        self.stored_as.as_ref().unwrap_or(&self.root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> SourceRoot {
        SourceRoot::new("/data").unwrap()
    }

    #[test]
    fn pattern_bounds_are_exact() {
        assert!(Pattern::new("a").is_ok());
        assert!(Pattern::new(&"a".repeat(MAX_PATTERN_BYTES)).is_ok());
        assert!(Pattern::new(&"a".repeat(MAX_PATTERN_BYTES + 1)).is_err());
        for hostile in ["", "!keep", "a\nb", "a\0", "\u{202E}x"] {
            assert!(Pattern::new(hostile).is_err(), "{hostile:?}");
        }
        assert_eq!(Pattern::new("*.tmp").unwrap().as_str(), "*.tmp");
    }

    #[test]
    fn the_count_of_excludes_is_bounded() {
        let mut spec = BackupSpec::new(root());
        for n in 0..MAX_EXCLUDES {
            spec = spec
                .exclude(Pattern::new(&format!("p{n}")).unwrap())
                .unwrap();
        }
        assert_eq!(spec.excludes().len(), MAX_EXCLUDES);
        let over = spec.exclude(Pattern::new("one-more").unwrap());
        assert_eq!(over, Err(RepoError::TooMany));
    }

    #[test]
    fn defaults_stay_on_one_file_system_and_record_the_root() {
        let spec = BackupSpec::new(root());
        assert!(spec.one_file_system());
        assert_eq!(spec.recorded_path().as_str(), "/data");
        let spec = spec
            .stored_as(SourceRoot::new("/etc").unwrap())
            .across_file_systems();
        assert!(!spec.one_file_system());
        assert_eq!(spec.recorded_path().as_str(), "/etc");
        assert_eq!(spec.root().as_str(), "/data");
    }
}
