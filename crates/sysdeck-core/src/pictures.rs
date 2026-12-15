//! Where a picture of the screen goes: a file among the pictures of the user, only theirs to read.

use std::env;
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

/// The folder named `name` among the pictures of the user, as their configuration says.
pub fn folder(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let home = PathBuf::from(env::var_os("HOME").ok_or("no home")?);
    let config = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    Ok(folder_in(name, &home, config.as_deref()))
}

/// The same, given the home and the folder of the configuration, if the user set one.
fn folder_in(name: &str, home: &Path, config: Option<&Path>) -> PathBuf {
    let config = config.map_or_else(|| home.join(".config"), Path::to_path_buf);
    let dirs = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    pictures(&dirs, home).join(Path::new(name))
}

/// The date and time now, as part of the name of a file.
pub fn stamp() -> String {
    let now = jiff::ZonedDateTime::now();
    format!(
        "{}-{:02}-{:02}_{:02}-{:02}-{:02}",
        now.year(),
        now.month(),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    )
}

#[cfg(test)]
mod tests;
