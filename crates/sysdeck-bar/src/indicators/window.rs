//! Opening the window of a panel for what an indicator cannot do in its menu (type a password,
//! change settings): `sysdeck-window --panel <key>`, started as the user with a fixed
//! argument list and no shell. The keys are those `sysdeck-window` takes.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;

pub const WIFI: &str = "wifi";
pub const AUDIO: &str = "audio";
pub const ETHERNET: &str = "ethernet";
pub const VPN: &str = "vpn";
pub const BLUETOOTH: &str = "bluetooth";
pub const BACKUPS: &str = "backups";

const PROGRAM: &str = "sysdeck-window";
const SEARCH: &str = "sysdeck-keyring-search";
const CLIPBOARD_SEARCH: &str = "sysdeck-clipboard-search";
const PRINTING_JOBS: &str = "sysdeck-printing-jobs";
const POWER_FLAG: &str = "--power";

/// The program beside the bar if there is one, else the one on the path.
fn program(name: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(name)))
        .filter(|beside| beside.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

/// Opens the window on the panel `key`. Says whether it started.
pub fn open(key: &'static str) -> bool {
    start(PROGRAM, &["--panel", key])
}

/// Opens the menu of the session (lock, log out, suspend, reboot, power off), which is
/// `sysdeck-window --power`. Says whether it started.
pub fn open_power() -> bool {
    start(PROGRAM, &[POWER_FLAG])
}

/// Opens the box that finds a password and copies it. Says whether it started.
pub fn open_search() -> bool {
    start(SEARCH, &[])
}

/// Opens the box that finds an entry of the clipboard history and puts it back. Says whether it
/// started.
pub fn open_clipboard_search() -> bool {
    start(CLIPBOARD_SEARCH, &[])
}

/// Opens the window of the Backups panel, where the copies are seen and asked for. Says whether it
/// started.
pub fn open_backups() -> bool {
    open(BACKUPS)
}

/// Opens the box with the print jobs of the user. Says whether it started.
pub fn open_printing_jobs() -> bool {
    start(PRINTING_JOBS, &[])
}

fn start(name: &str, arguments: &[&str]) -> bool {
    let started = Command::new(program(name))
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match started {
        Ok(mut child) => {
            // Reaped when it ends, so it does not stay as a zombie of the bar.
            thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_window::mode::Panel;

    use super::*;

    #[test]
    fn the_flag_is_the_one_that_opens_the_menu_of_the_session() {
        assert_eq!(
            sysdeck_window::mode::Mode::Power.arguments(),
            vec![POWER_FLAG.to_owned()]
        );
    }

    #[test]
    fn the_clipboard_box_is_a_program_that_may_ask_the_history() {
        assert!(sysdeck_clipboardd::owners::OWNERS.contains(&CLIPBOARD_SEARCH));
    }

    #[test]
    fn the_jobs_box_is_a_program_that_may_ask_the_printing_service() {
        assert!(sysdeck_printingd::owners::OWNERS.contains(&PRINTING_JOBS));
    }

    #[test]
    fn a_program_that_is_not_there_does_not_start() {
        assert!(!start("sysdeck-no-such-program-for-the-test", &[]));
    }

    #[test]
    fn the_keys_are_panels_the_window_takes() {
        for key in [WIFI, AUDIO, ETHERNET, VPN, BLUETOOTH] {
            assert!(Panel::from_key(key).is_some(), "{key}");
        }
    }
}
