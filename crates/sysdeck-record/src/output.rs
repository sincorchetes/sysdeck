//! Where the video is saved: `~/Videos`, in a file named after the moment it started.

use std::env;
use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;

use jiff::ZonedDateTime;

/// `sysdeck-2026-12-12_21-30-05.mp4`
pub fn file_name(now: &ZonedDateTime) -> String {
    format!("sysdeck-{}.mp4", now.strftime("%Y-%m-%d_%H-%M-%S"))
}

/// The folder of the videos of the user, made if it is not there.
pub fn folder() -> io::Result<PathBuf> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .ok_or_else(|| io::Error::other("there is no home folder"))?;
    let folder = home.join("Videos");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn the_name_is_the_moment_it_started() {
        let moment = date(2026, 12, 12).at(21, 30, 5, 0).in_tz("UTC").unwrap();
        assert_eq!(file_name(&moment), "sysdeck-2026-12-12_21-30-05.mp4");
    }

    #[test]
    fn the_name_has_no_slash_and_no_space() {
        let name = file_name(&ZonedDateTime::now());
        assert!(!name.contains('/') && !name.contains(' '), "{name}");
        assert!(name.starts_with("sysdeck-") && name.ends_with(".mp4"));
    }
}
