//! The request to dim the screens, as a file in the folder of the session: the session service
//! writes it when the lock is about to come, and takes it away when somebody is back. The
//! compositor draws darker over the monitors that have no backlight to lower.
//!
//! It holds a number that is new for each request, so that a compositor that already
//! undimmed on its own, at the first key, is not told again by the file still being there.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use crate::Folders;

/// More than a number of this kind takes.
const LONGEST: u64 = 32;

/// Asks for the screens to be dimmed, with a `request` that has not been used before.
pub fn ask(folders: &Folders, request: u64) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folders.session)?;
    let path = folders.dim();
    let temporary = folders.session.join(format!(".dim.{}", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    file.write_all(request.to_string().as_bytes())?;
    fs::rename(&temporary, path)
}

/// Takes the request away. Nothing asked is not an error.
pub fn clear(folders: &Folders) -> io::Result<()> {
    match fs::remove_file(folders.dim()) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The request that is there, if there is one that makes sense.
pub fn asked(folders: &Folders) -> Option<u64> {
    read_number(&folders.dim())
}

fn read_number(path: &Path) -> Option<u64> {
    let mut text = String::new();
    // One byte more than is believed, to tell a long file from one that just fits.
    fs::File::open(path)
        .ok()?
        .take(LONGEST + 1)
        .read_to_string(&mut text)
        .ok()?;
    if u64::try_from(text.len()).ok()? > LONGEST {
        return None;
    }
    text.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::testing::TempDir;

    fn folders(home: &TempDir) -> Folders {
        Folders {
            config: home.path().join("config"),
            session: home.path().join("session"),
        }
    }

    #[test]
    fn a_request_is_written_for_the_user_alone_read_and_taken_away() {
        let home = TempDir::new();
        let folders = folders(&home);
        assert_eq!(asked(&folders), None);

        ask(&folders, 7).unwrap();
        assert_eq!(asked(&folders), Some(7));
        let mode = fs::metadata(folders.dim()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        ask(&folders, 8).unwrap();
        assert_eq!(asked(&folders), Some(8));
        clear(&folders).unwrap();
        assert_eq!(asked(&folders), None);
        // Nothing asked is not an error.
        clear(&folders).unwrap();
    }

    #[test]
    fn what_is_not_a_number_or_is_too_long_is_not_a_request() {
        let home = TempDir::new();
        let folders = folders(&home);
        fs::create_dir_all(&folders.session).unwrap();
        for text in ["dim", "-1", "", "99999999999999999999999"] {
            fs::write(folders.dim(), text).unwrap();
            assert_eq!(asked(&folders), None, "{text:?}");
        }
        fs::write(folders.dim(), format!("{}1", "0".repeat(40))).unwrap();
        assert_eq!(asked(&folders), None);
        // The longest that is believed is thirty-two bytes, and not one more.
        fs::write(folders.dim(), format!("{}7", "0".repeat(31))).unwrap();
        assert_eq!(asked(&folders), Some(7));
        fs::write(folders.dim(), format!("{}7", "0".repeat(32))).unwrap();
        assert_eq!(asked(&folders), None);
    }

    #[test]
    fn a_folder_with_that_name_is_not_a_request_and_cannot_be_cleared_as_one() {
        let home = TempDir::new();
        let folders = folders(&home);
        fs::create_dir_all(folders.dim()).unwrap();
        assert_eq!(asked(&folders), None);
        assert!(clear(&folders).is_err());
    }
}
