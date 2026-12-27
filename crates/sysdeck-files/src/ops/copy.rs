//! Copying a file or a folder with what is in it. Links are copied as links, what is not a
//! file, a folder or a link (a socket, a pipe, a device) is left out, and the size of the
//! tree is bounded. A copy belongs to whoever makes it, so it never keeps the bits that run a
//! file as its owner or its group (as `cp` does without `-p`).

use std::{
    fs::{self, File, OpenOptions},
    io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink},
    path::Path,
};

use rustix::fs::OFlags;

/// Most entries one copy makes.
const MAX_ENTRIES: usize = 100_000;
/// Deepest a copied tree may go.
const MAX_DEPTH: usize = 64;
/// What a copied file keeps of its mode: who may read, write and run it.
const FILE_MODE: u32 = 0o777;
/// What a copied folder keeps: the same and the sticky bit.
const FOLDER_MODE: u32 = 0o1777;

/// Copies `source` to `destination`, which must not exist. If it fails half way, what was
/// made is taken away again.
pub(super) fn tree(source: &Path, destination: &Path) -> io::Result<()> {
    let mut copy = Copy {
        left: MAX_ENTRIES,
        made_top: false,
    };
    let result = copy.entry(source, destination, 0);
    if result.is_err() && copy.made_top {
        let _ = super::remove(destination);
    }
    result
}

struct Copy {
    left: usize,
    /// Whether the first thing, the one that was asked for, has been made: only then is
    /// there something of ours to take away if the copy fails.
    made_top: bool,
}

impl Copy {
    fn entry(&mut self, source: &Path, destination: &Path, depth: usize) -> io::Result<()> {
        if depth > MAX_DEPTH {
            return Err(too_big("it is nested too deep"));
        }
        self.left = self
            .left
            .checked_sub(1)
            .ok_or_else(|| too_big("it has too many entries"))?;
        let metadata = fs::symlink_metadata(source)?;
        let kind = metadata.file_type();
        if kind.is_symlink() {
            symlink(fs::read_link(source)?, destination)?;
            self.made_top |= depth == 0;
        } else if kind.is_dir() {
            fs::DirBuilder::new().mode(0o700).create(destination)?;
            self.made_top |= depth == 0;
            self.fill(source, destination, depth)?;
            let mode = metadata.permissions().mode() & FOLDER_MODE;
            fs::set_permissions(destination, fs::Permissions::from_mode(mode))?;
        } else if kind.is_file() {
            self.file(
                source,
                destination,
                metadata.permissions().mode() & FILE_MODE,
            )?;
            self.made_top |= depth == 0;
        } else if depth == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a socket, a pipe or a device is not copied",
            ));
        }
        Ok(())
    }

    fn fill(&mut self, source: &Path, destination: &Path, depth: usize) -> io::Result<()> {
        for child in fs::read_dir(source)? {
            let child = child?;
            self.entry(
                &child.path(),
                &destination.join(child.file_name()),
                depth + 1,
            )?;
        }
        Ok(())
    }

    fn file(&mut self, source: &Path, destination: &Path, mode: u32) -> io::Result<()> {
        let mut from = open_regular(source)?;
        let mut to = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(destination)?;
        io::copy(&mut from, &mut to)?;
        to.set_permissions(fs::Permissions::from_mode(mode))
    }
}

/// Opens a regular file for reading. A link or a pipe put there since it was looked at is
/// not followed or waited for.
fn open_regular(path: &Path) -> io::Result<File> {
    let flags = (OFlags::NOFOLLOW | OFlags::NONBLOCK).bits();
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(i32::try_from(flags).unwrap_or(0))
        .open(path)?;
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ))
    }
}

fn too_big(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}
