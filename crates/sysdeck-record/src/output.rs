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

/// The folder of the videos of the user, or the one they chose, made if it is not there.
pub fn folder(chosen: Option<PathBuf>) -> io::Result<PathBuf> {
    let folder = match chosen {
        Some(folder) => folder,
        None => home_videos(env::var_os("HOME"))?,
    };
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    Ok(folder)
}

/// `~/Videos`, if there is a home folder that is complete.
fn home_videos(home: Option<std::ffi::OsString>) -> io::Result<PathBuf> {
    home.map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .map(|home| home.join("Videos"))
        .ok_or_else(|| io::Error::other("there is no home folder"))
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
    fn the_folder_that_was_chosen_is_made_for_the_user_alone_and_is_the_one_used() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!("sysdeck-folder-{}", std::process::id()));
        let chosen = base.join("a").join("b");
        assert_eq!(folder(Some(chosen.clone())).unwrap(), chosen);
        let mode = fs::metadata(&chosen).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        // Again, with the folder there, is not an error.
        assert_eq!(folder(Some(chosen.clone())).unwrap(), chosen);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn with_no_folder_chosen_it_is_videos_in_a_complete_home() {
        use std::ffi::OsString;
        assert_eq!(
            home_videos(Some(OsString::from("/home/alice"))).unwrap(),
            PathBuf::from("/home/alice/Videos")
        );
        assert!(home_videos(None).is_err());
        assert!(home_videos(Some(OsString::from("home"))).is_err());
    }

    #[test]
    fn the_name_has_no_slash_and_no_space() {
        let name = file_name(&ZonedDateTime::now());
        assert!(!name.contains('/') && !name.contains(' '), "{name}");
        assert!(name.starts_with("sysdeck-") && name.ends_with(".mp4"));
    }
}
