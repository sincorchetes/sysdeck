//! What is done, when the service starts, with a change that was cut short.
//!
//! The copies of the folder of state say what each file was (`old`), what the change would
//! have made it (`new`) and which file it wrote (`inode`). A file that is now the new text is
//! done; one that is still the file that was written, but is neither, is given its old text
//! back. **One that is another file is left as it is** (finding A-17 of the audit of
//! 2026-12-29): `useradd`, `gpasswd` and `vigr` write a new file and rename it over the old,
//! so a file with another inode was changed by them after the cut, and giving it the old text
//! would undo what they did.

use std::{
    fs::{self, File},
    io,
    os::unix::fs::MetadataExt,
    path::Path,
};

use super::{Disk, FILES, lock, open, read_bounded, write_in_place};

/// What was kept of one file.
struct Kept {
    name: &'static str,
    old: String,
    new: String,
    /// The file that the change wrote; none in the copies of an older version.
    inode: Option<String>,
}

impl Disk {
    /// Puts the files back as they were if a change was cut short: any file that is still the
    /// one that was written, and is not what the change would have made it (all of them, or
    /// none), is given back its old text. The files are locked as a change locks them.
    pub fn recover(&self) -> io::Result<()> {
        let state = self.state();
        let kept: Vec<Kept> = FILES
            .iter()
            .filter_map(|name| {
                Some(Kept {
                    name,
                    old: read_kept(&state, name, "old")?,
                    new: read_kept(&state, name, "new")?,
                    inode: read_kept(&state, name, "inode"),
                })
            })
            .collect();
        let done = kept
            .iter()
            .all(|k| self.read_etc(k.name).is_ok_and(|now| now == k.new));
        if !kept.is_empty() && !done {
            for k in &kept {
                let file = open(&self.etc(k.name), true)?;
                lock::take_if(true, &file)?;
                let here = inode_of(&file)?;
                if k.inode.as_ref().is_some_and(|inode| *inode != here) {
                    eprintln!(
                        "sysdeck-groupd: /etc/{} was replaced since a change was cut short; \
                         it is left as it is",
                        k.name
                    );
                    continue;
                }
                if read_bounded(file.try_clone()?)? != k.old {
                    write_in_place(&file, &k.old)?;
                }
            }
        }
        forget(&state)
    }

    /// A file of `etc` as it is now: opened as `open` does, and read up to the most that is read.
    fn read_etc(&self, name: &str) -> io::Result<String> {
        read_bounded(open(&self.etc(name), false)?)
    }
}

/// Which file this is: its device and its inode.
pub(super) fn inode_of(file: &File) -> io::Result<String> {
    let meta = file.metadata()?;
    Ok(format!("{}:{}", meta.dev(), meta.ino()))
}

/// A copy kept in the folder of state, if it is there and is not too big.
fn read_kept(state: &Path, name: &str, which: &str) -> Option<String> {
    read_bounded(File::open(state.join(format!("{name}.{which}"))).ok()?).ok()
}

/// The copies are not wanted any more. That they are gone is written to the disk too: copies
/// that came back after a loss of power would be taken for a change cut short.
pub(super) fn forget(state: &Path) -> io::Result<()> {
    for name in FILES {
        for which in ["old", "new", "inode"] {
            let _ = fs::remove_file(state.join(format!("{name}.{which}")));
        }
    }
    match File::open(state) {
        Ok(folder) => folder.sync_all(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}
