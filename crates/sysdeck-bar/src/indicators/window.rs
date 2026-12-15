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

const PROGRAM: &str = "sysdeck-window";
const POWER_FLAG: &str = "--power";

/// The program beside the bar if there is one, else the one on the path.
fn program() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(PROGRAM)))
        .filter(|beside| beside.is_file())
        .unwrap_or_else(|| PathBuf::from(PROGRAM))
}

/// Opens the window on the panel `key`. Says whether it started.
pub fn open(key: &'static str) -> bool {
    start(&["--panel", key])
}

/// Opens the menu of the session (lock, log out, suspend, reboot, power off), which is
/// `sysdeck-window --power`. Says whether it started.
pub fn open_power() -> bool {
    start(&[POWER_FLAG])
}

fn start(arguments: &[&str]) -> bool {
    let started = Command::new(program())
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
    fn the_keys_are_panels_the_window_takes() {
        for key in [WIFI, AUDIO, ETHERNET, VPN, BLUETOOTH] {
            assert!(Panel::from_key(key).is_some(), "{key}");
        }
    }
}
