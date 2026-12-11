//! Where a screenshot goes: a file among the pictures of the user, only theirs to read.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// More than `user-dirs.dirs` ever is.
const MOST: usize = 16 * 1024;
/// How many in one second before giving up.
const TRIES: u32 = 100;

/// The folder of pictures that `user-dirs.dirs` names, else `~/Pictures`.
pub fn pictures(user_dirs: &str, home: &Path) -> PathBuf {
    let named = user_dirs
        .get(..MOST)
        .unwrap_or(user_dirs)
        .lines()
        .find_map(|line| {
            let value = line.trim().strip_prefix("XDG_PICTURES_DIR=")?;
            let value = value.strip_prefix('"')?.strip_suffix('"')?;
            match value.strip_prefix("$HOME/") {
                Some(under) if !under.is_empty() => Some(home.join(under)),
                _ => Path::new(value).is_absolute().then(|| PathBuf::from(value)),
            }
        });
    named.unwrap_or_else(|| home.join("Pictures"))
}

/// Writes `content` in `folder`, made if need be, under a name from `stamp` that no file has.
pub fn save(folder: &Path, stamp: &str, content: &[u8]) -> Result<PathBuf, Box<dyn Error>> {
    fs::create_dir_all(folder)?;
    for turn in 0..TRIES {
        let name = match turn {
            0 => format!("screenshot-{stamp}.png"),
            _ => format!("screenshot-{stamp}-{turn}.png"),
        };
        let path = folder.join(name);
        let made = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path);
        match made {
            Ok(mut file) => {
                file.write_all(content)?;
                return Ok(path);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err("too many screenshots at once".into())
}

#[cfg(test)]
mod tests;
