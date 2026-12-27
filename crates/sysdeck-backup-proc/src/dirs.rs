//! The folders where the tools are, as a unit gives them: `--bin-dir /usr/sbin:/usr/bin`. A distribution
//! does not keep them all in one (Debian has `lvs` in `sbin` and `mount` in `bin`), so each tool is the
//! one in the first folder that has it, and **never one found by `PATH`**: the list is written in the
//! unit, which root owns.

use std::path::{Path, PathBuf};

/// More folders than this is not a list of tools.
pub const MOST_FOLDERS: usize = 8;

/// A list of absolute folders, in the order they are looked in, with none twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolDirs(Vec<PathBuf>);

impl ToolDirs {
    /// The folders of `text`, separated by `:` like a `PATH`. The reason is for the person who wrote
    /// the unit: an empty part (a `:` at the ends or two together, which a shell may read as `.`), a
    /// folder that is not absolute, one that is twice, or more than [`MOST_FOLDERS`] is refused.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let mut folders: Vec<PathBuf> = Vec::new();
        for part in text.split(':') {
            if part.is_empty() {
                return Err("a folder of --bin-dir is empty");
            }
            let folder = PathBuf::from(part);
            if !folder.is_absolute() {
                return Err("a folder of --bin-dir is not absolute");
            }
            if folders.contains(&folder) {
                return Err("a folder of --bin-dir is given twice");
            }
            folders.push(folder);
        }
        if folders.len() > MOST_FOLDERS {
            return Err("--bin-dir has too many folders");
        }
        Ok(Self(folders))
    }

    /// One folder, for a caller that has only one (and for the tests).
    pub fn one(folder: &Path) -> Self {
        Self(vec![folder.to_path_buf()])
    }

    /// The tool `name`: in the first folder that has a file of that name, and where there is none, in
    /// the first folder, where it will fail to start with the error that says so.
    pub fn find(&self, name: &str) -> PathBuf {
        self.0
            .iter()
            .map(|folder| folder.join(name))
            .find(|path| path.is_file())
            .unwrap_or_else(|| {
                self.0
                    .first()
                    .map_or_else(|| PathBuf::from(name), |folder| folder.join(name))
            })
    }

    /// What the tools find their own helpers by: the same folders, in the same order.
    pub fn path_env(&self) -> PathBuf {
        PathBuf::from(
            self.0
                .iter()
                .map(|folder| folder.as_os_str())
                .collect::<Vec<_>>()
                .join(std::ffi::OsStr::new(":")),
        )
    }
}
