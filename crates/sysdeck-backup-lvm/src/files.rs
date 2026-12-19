//! How this crate opens a file of its own: a link in the place of the file is never followed.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::OFlags;

pub fn open(path: &Path, create: bool) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(create)
        .create(create)
        .truncate(false)
        .mode(0o600)
        .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
        .open(path)
}

pub fn run_file(dir: &Path, run: impl std::fmt::Display, suffix: &str) -> std::path::PathBuf {
    dir.join(format!("{run}.{suffix}"))
}
