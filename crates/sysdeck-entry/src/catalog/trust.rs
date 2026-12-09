//! Whether the place a session comes from can be trusted: only its owner, who is `root` in a
//! real machine, may have put it there or may change it.
//!
//! Without this a user could drop a `.desktop` file in a folder they can write and have the
//! login manager run it. The check is made on what is opened (`fstat` of the file) and on every
//! folder from the anchor down to the folder of sessions, so nothing can be swapped between the
//! check and the use except by whoever already owns the place.

use std::{
    fs::{self, File},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// Group and others may write.
const OTHERS_WRITE: u32 = 0o022;
const STICKY: u32 = 0o1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// It is not there, or cannot be read: the usual case of a folder that no package filled.
    Unreadable,
    NotADirectory,
    NotAFile,
    /// The folder is not under the anchor.
    OutsideAnchor,
    WrongOwner,
    /// Someone other than the owner can write it, so can change what it holds.
    WritableByOthers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Distrust {
    pub path: PathBuf,
    pub why: Why,
}

impl Distrust {
    fn new(path: &Path, why: Why) -> Self {
        Self {
            path: path.to_owned(),
            why,
        }
    }
}

pub struct Trust {
    uid: u32,
    anchor: PathBuf,
}

impl Trust {
    /// What a real machine trusts: places that `root` owns, from `/` down.
    pub fn root() -> Self {
        Self::new(0, "/")
    }

    /// Trusts places that `uid` owns, from `anchor` down (the tests use their own folder).
    pub fn new(uid: u32, anchor: impl Into<PathBuf>) -> Self {
        Self {
            uid,
            anchor: anchor.into(),
        }
    }

    /// The real path of `dir` if it and every folder above it, up to the anchor, is trusted.
    /// Links are followed first (on NixOS the folder is one), and what they lead to is checked.
    ///
    /// Every folder must be owned by the trusted user and not writable by group or others. The
    /// exception is a folder **above** the last one that has the sticky bit (`/nix/store` is
    /// group-writable that way): others can add entries there but not replace or remove ones
    /// they do not own. The last folder, where the sessions are, has no exception.
    pub fn check_dir(&self, dir: &Path) -> Result<PathBuf, Distrust> {
        let real = fs::canonicalize(dir).map_err(|_| Distrust::new(dir, Why::Unreadable))?;
        let anchor = fs::canonicalize(&self.anchor)
            .map_err(|_| Distrust::new(&self.anchor, Why::Unreadable))?;
        if !real.starts_with(&anchor) {
            return Err(Distrust::new(&real, Why::OutsideAnchor));
        }
        let chain = real
            .ancestors()
            .take_while(|path| path.starts_with(&anchor));
        for (depth, path) in chain.enumerate() {
            let meta = fs::metadata(path).map_err(|_| Distrust::new(path, Why::Unreadable))?;
            if !meta.is_dir() {
                return Err(Distrust::new(path, Why::NotADirectory));
            }
            if meta.uid() != self.uid {
                return Err(Distrust::new(path, Why::WrongOwner));
            }
            let is_last = depth == 0;
            let writable = meta.mode() & OTHERS_WRITE != 0;
            let sticky = meta.mode() & STICKY != 0;
            if writable && (is_last || !sticky) {
                return Err(Distrust::new(path, Why::WritableByOthers));
            }
        }
        Ok(real)
    }

    /// Opens `path` if what it leads to is a regular file of the trusted user that others cannot
    /// write. The file is checked once opened, on the descriptor, so it cannot be swapped for
    /// another between the check and the read. A link is followed (NixOS links to its store).
    pub fn open_file(&self, path: &Path) -> Result<File, Distrust> {
        let unreadable = |_| Distrust::new(path, Why::Unreadable);
        let file = File::open(path).map_err(unreadable)?;
        let meta = file.metadata().map_err(unreadable)?;
        if !meta.is_file() {
            return Err(Distrust::new(path, Why::NotAFile));
        }
        if meta.uid() != self.uid {
            return Err(Distrust::new(path, Why::WrongOwner));
        }
        if meta.mode() & OTHERS_WRITE != 0 {
            return Err(Distrust::new(path, Why::WritableByOthers));
        }
        Ok(file)
    }
}

#[cfg(test)]
mod tests;
