//! Whether the screen is being seen, as a file in the folder of the session: the compositor
//! writes how many sessions of capture are open and takes the file away when there are none;
//! the bar reads it to say so. Only the user can write or read it.

use std::io;

use crate::Folders;
use crate::number::{get, put, take_away};

/// Says how many sessions of capture are open. None takes the file away.
pub fn set(folders: &Folders, open: u64) -> io::Result<()> {
    if open == 0 {
        take_away(&folders.capture())
    } else {
        put(folders, "capture", open)
    }
}

/// How many sessions of capture are open, as the compositor said: none if it said nothing or
/// what it said makes no sense.
pub fn open(folders: &Folders) -> u64 {
    get(&folders.capture()).unwrap_or(0)
}

/// Asks the recorder that is running to stop: the compositor writes it when the key of
/// recording is pressed again, and the recorder looks for it while it records.
pub fn ask_stop(folders: &Folders) -> io::Result<()> {
    put(folders, "record-stop", 1)
}

/// Whether the recorder was asked to stop.
pub fn stop_asked(folders: &Folders) -> bool {
    get(&folders.record_stop()).is_some()
}

/// Forgets a request to stop: a recorder does it when it starts, so that one left by another
/// is not taken for its own.
pub fn clear_stop(folders: &Folders) -> io::Result<()> {
    take_away(&folders.record_stop())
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
    fn the_number_is_written_for_the_user_alone_and_none_takes_it_away() {
        let home = TempDir::new();
        let folders = folders(&home);
        assert_eq!(open(&folders), 0);
        set(&folders, 2).unwrap();
        assert_eq!(open(&folders), 2);
        let mode = fs::metadata(folders.capture())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        set(&folders, 1).unwrap();
        assert_eq!(open(&folders), 1);
        set(&folders, 0).unwrap();
        assert_eq!(open(&folders), 0);
        assert!(!folders.capture().exists());
        // Nothing open is not an error.
        set(&folders, 0).unwrap();
    }

    #[test]
    fn what_is_not_a_number_says_nothing_is_captured() {
        let home = TempDir::new();
        let folders = folders(&home);
        fs::create_dir_all(&folders.session).unwrap();
        for text in ["yes", "-1", "", "99999999999999999999999"] {
            fs::write(folders.capture(), text).unwrap();
            assert_eq!(open(&folders), 0, "{text:?}");
        }
    }

    #[test]
    fn it_does_not_leave_a_temporary_file_behind() {
        let home = TempDir::new();
        let folders = folders(&home);
        set(&folders, 3).unwrap();
        let names: Vec<_> = fs::read_dir(&folders.session)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["capture"]);
    }

    #[test]
    fn a_request_to_stop_is_seen_until_it_is_forgotten() {
        let home = TempDir::new();
        let folders = folders(&home);
        assert!(!stop_asked(&folders));
        ask_stop(&folders).unwrap();
        assert!(stop_asked(&folders));
        let mode = fs::metadata(folders.record_stop())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        clear_stop(&folders).unwrap();
        assert!(!stop_asked(&folders));
        // Nothing asked is not an error.
        clear_stop(&folders).unwrap();
    }

    #[test]
    fn stopping_and_counting_do_not_get_mixed_up() {
        let home = TempDir::new();
        let folders = folders(&home);
        ask_stop(&folders).unwrap();
        assert_eq!(open(&folders), 0);
        set(&folders, 2).unwrap();
        assert!(stop_asked(&folders));
        set(&folders, 0).unwrap();
        assert!(stop_asked(&folders));
    }
}
