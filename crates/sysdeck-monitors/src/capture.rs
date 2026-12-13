//! Whether the screen is being seen, as a file in the folder of the session: the compositor
//! writes how many sessions of capture are open and takes the file away when there are none;
//! the bar reads it to say so. Only the user can write or read it.

use std::io;

use crate::Folders;
use crate::number::{get, get_list, put, put_text, take_away};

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

/// Says which part of the screen the user chose to record: left, top, width and height in the
/// pixels of the picture of the screen. The program that asked them to drag writes it, and the
/// compositor, which waits for it, starts the recorder with it.
pub fn pick(folders: &Folders, area: [u32; 4]) -> io::Result<()> {
    let [x, y, width, height] = area;
    put_text(folders, "record-area", &format!("{x} {y} {width} {height}"))
}

/// The area that was chosen, if one was and it makes sense: four numbers and a size that is
/// not nothing.
pub fn picked(folders: &Folders) -> Option<[u32; 4]> {
    let area = get_list::<4>(&folders.record_area())?;
    (area[2] > 0 && area[3] > 0).then_some(area)
}

/// Forgets the area: whoever took it does, so that it is not used twice.
pub fn clear_pick(folders: &Folders) -> io::Result<()> {
    take_away(&folders.record_area())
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

/// Pauses the recording that is going on, or goes on with it if it was paused: the compositor
/// does it when the key of pausing is pressed, and the recorder looks for the file while it
/// records. Whether it is paused now.
pub fn toggle_pause(folders: &Folders) -> io::Result<bool> {
    if paused(folders) {
        take_away(&folders.record_pause())?;
        Ok(false)
    } else {
        put(folders, "record-pause", 1)?;
        Ok(true)
    }
}

/// Whether the recording is paused.
pub fn paused(folders: &Folders) -> bool {
    get(&folders.record_pause()).is_some()
}

/// Forgets a pause: a recorder does it when it starts and when it ends, so that one left by
/// another is not taken for its own.
pub fn clear_pause(folders: &Folders) -> io::Result<()> {
    take_away(&folders.record_pause())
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
    fn the_key_of_pausing_pauses_and_goes_on_by_turns_for_the_user_alone() {
        let home = TempDir::new();
        let folders = folders(&home);
        assert!(!paused(&folders));
        assert!(toggle_pause(&folders).unwrap());
        assert!(paused(&folders));
        let mode = fs::metadata(folders.record_pause())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(!toggle_pause(&folders).unwrap());
        assert!(!paused(&folders));
        // Forgetting what is not there is not an error, and what is there goes.
        clear_pause(&folders).unwrap();
        toggle_pause(&folders).unwrap();
        clear_pause(&folders).unwrap();
        assert!(!paused(&folders));
    }

    #[test]
    fn pausing_and_stopping_do_not_get_mixed_up() {
        let home = TempDir::new();
        let folders = folders(&home);
        toggle_pause(&folders).unwrap();
        assert!(!stop_asked(&folders));
        ask_stop(&folders).unwrap();
        clear_stop(&folders).unwrap();
        assert!(paused(&folders));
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

    #[test]
    fn an_area_is_written_for_the_user_alone_read_and_forgotten() {
        let home = TempDir::new();
        let folders = folders(&home);
        assert_eq!(picked(&folders), None);
        pick(&folders, [10, 20, 300, 200]).unwrap();
        assert_eq!(picked(&folders), Some([10, 20, 300, 200]));
        let mode = fs::metadata(folders.record_area())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        clear_pick(&folders).unwrap();
        assert_eq!(picked(&folders), None);
        // Nothing chosen is not an error.
        clear_pick(&folders).unwrap();
    }

    #[test]
    fn what_is_not_an_area_is_not_one() {
        let home = TempDir::new();
        let folders = folders(&home);
        fs::create_dir_all(&folders.session).unwrap();
        let wrong = [
            "",
            "1 2 3",
            "1 2 3 4 5",
            "1 2 3 x",
            "-1 2 3 4",
            "1 2 0 4",
            "1 2 3 0",
            "1 2 3 99999999999",
        ];
        for text in wrong {
            fs::write(folders.record_area(), text).unwrap();
            assert_eq!(picked(&folders), None, "{text:?}");
        }
        // Too long to be believed, however many numbers it holds.
        fs::write(folders.record_area(), format!("1 2 3 4{}", " ".repeat(200))).unwrap();
        assert_eq!(picked(&folders), None);
        fs::write(folders.record_area(), "  1   2 3\n4\n").unwrap();
        assert_eq!(picked(&folders), Some([1, 2, 3, 4]));
    }
}
