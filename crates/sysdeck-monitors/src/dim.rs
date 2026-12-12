//! The request to dim the screens, as a file in the folder of the session: the session service
//! writes it when the lock is about to come, and takes it away when somebody is back. The
//! compositor draws darker over the monitors that have no backlight to lower.
//!
//! It holds a number that is new for each request, so that a compositor that already
//! undimmed on its own, at the first key, is not told again by the file still being there.

use std::io;

use crate::Folders;
use crate::number::{get, put, take_away};

/// Asks for the screens to be dimmed, with a `request` that has not been used before.
pub fn ask(folders: &Folders, request: u64) -> io::Result<()> {
    put(folders, "dim", request)
}

/// Takes the request away. Nothing asked is not an error.
pub fn clear(folders: &Folders) -> io::Result<()> {
    take_away(&folders.dim())
}

/// The request that is there, if there is one that makes sense.
pub fn asked(folders: &Folders) -> Option<u64> {
    get(&folders.dim())
}

#[cfg(test)]
mod tests {
    use std::fs;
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
