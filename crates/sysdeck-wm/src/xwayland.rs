//! X11 programs (games, Steam) through `xwayland-satellite`: a program of its own that is an
//! ordinary client of ours and the window manager of its X server, so a bug in either stays out
//! of the compositor.

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Child, Command};
use std::thread;
use std::time::{Duration, Instant};

use crate::state::State;

const PROGRAM: &str = "xwayland-satellite";
/// Displays looked at before giving up.
const DISPLAYS: u32 = 32;
/// Time before starting again; each quick failure in a row doubles it.
const FIRST_DELAY: Duration = Duration::from_secs(1);
/// What a program that ran this long did well: the failures before it are forgotten.
const HEALTHY: Duration = Duration::from_secs(60);
/// Quick failures in a row after which it is left stopped, so a broken one does not loop.
const GIVE_UP_AFTER: u32 = 5;

impl State {
    /// Starts `xwayland-satellite`, or what `SYSDECK_WM_XWAYLAND` names; an empty name is no X.
    /// Programs started afterwards are told its display. It is started again if it stops.
    pub fn start_xwayland(&mut self) {
        let program = env::var_os("SYSDECK_WM_XWAYLAND").unwrap_or_else(|| PROGRAM.into());
        if program.is_empty() {
            return;
        }
        let taken = |number: u32| {
            leftovers(number)
                .iter()
                .any(|path| Path::new(path).exists())
        };
        let Some(number) = free_display(taken) else {
            eprintln!("sysdeck-wm: no free X display");
            return;
        };
        let display = format!(":{number}");
        let mut command = self.command(&program);
        command.arg(&display);
        match command.spawn() {
            Ok(child) => {
                self.x_display = Some(OsString::from(display));
                thread::spawn(move || keep_running(child, command, number));
            }
            Err(error) => eprintln!(
                "sysdeck-wm: X programs will not run, no {}: {error}",
                program.to_string_lossy()
            ),
        }
    }
}

/// Waits for the program and starts it again where it stopped, on the same display, so the
/// programs that were told it connect to the new one.
fn keep_running(mut child: Child, mut command: Command, number: u32) {
    let mut failures = 0;
    loop {
        let started = Instant::now();
        let status = child.wait();
        let ran = started.elapsed();
        eprintln!("sysdeck-wm: X programs stopped after {ran:?}: {status:?}");
        let Some((delay, quick)) = after_stopping(ran, failures) else {
            eprintln!("sysdeck-wm: X programs stay stopped: they failed {GIVE_UP_AFTER} times");
            return;
        };
        failures = quick;
        thread::sleep(delay);
        for path in leftovers(number) {
            // Left by the one that stopped; nobody else has this display.
            let _ = fs::remove_file(path);
        }
        match command.spawn() {
            Ok(started_again) => child = started_again,
            Err(error) => {
                eprintln!("sysdeck-wm: X programs could not start again: {error}");
                return;
            }
        }
    }
}

/// How long to wait before starting again and how many quick failures there are now, or
/// nothing once there are too many. `failures` are those before this one.
fn after_stopping(ran: Duration, failures: u32) -> Option<(Duration, u32)> {
    let quick = if ran >= HEALTHY {
        0
    } else {
        failures.saturating_add(1)
    };
    if quick >= GIVE_UP_AFTER {
        return None;
    }
    let doubled = 1_u32
        .checked_shl(quick.saturating_sub(1))
        .unwrap_or(u32::MAX);
    Some((FIRST_DELAY.saturating_mul(doubled), quick))
}

/// The files a display leaves in `/tmp`: its socket and its lock.
fn leftovers(number: u32) -> [String; 2] {
    [
        format!("/tmp/.X11-unix/X{number}"),
        format!("/tmp/.X{number}-lock"),
    ]
}

fn free_display(taken: impl Fn(u32) -> bool) -> Option<u32> {
    (0..=DISPLAYS).find(|number| !taken(*number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_display_nobody_has_is_taken() {
        assert_eq!(free_display(|_| false), Some(0));
        assert_eq!(free_display(|n| n < 2), Some(2));
        assert_eq!(free_display(|n| n < DISPLAYS), Some(DISPLAYS));
        assert_eq!(free_display(|_| true), None);
    }

    #[test]
    fn a_display_leaves_its_socket_and_its_lock() {
        assert_eq!(
            leftovers(3),
            ["/tmp/.X11-unix/X3".to_owned(), "/tmp/.X3-lock".to_owned()]
        );
    }

    #[test]
    fn each_quick_failure_waits_twice_as_long_until_it_gives_up() {
        let quick = Duration::from_secs(2);
        assert_eq!(after_stopping(quick, 0), Some((Duration::from_secs(1), 1)));
        assert_eq!(after_stopping(quick, 1), Some((Duration::from_secs(2), 2)));
        assert_eq!(after_stopping(quick, 2), Some((Duration::from_secs(4), 3)));
        assert_eq!(after_stopping(quick, 3), Some((Duration::from_secs(8), 4)));
        assert_eq!(after_stopping(quick, 4), None);
    }

    #[test]
    fn a_program_that_ran_well_starts_again_with_the_failures_forgotten() {
        assert_eq!(
            after_stopping(HEALTHY, 4),
            Some((Duration::from_secs(1), 0))
        );
        assert_eq!(after_stopping(HEALTHY - Duration::from_millis(1), 4), None);
    }
}
