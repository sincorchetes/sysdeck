//! X11 programs (games, Steam) through `xwayland-satellite`: a program of its own that is an
//! ordinary client of ours and the window manager of its X server, so a bug in either stays out
//! of the compositor.

use std::env;
use std::ffi::OsString;
use std::path::Path;

use crate::state::State;

const PROGRAM: &str = "xwayland-satellite";
/// Displays looked at before giving up.
const DISPLAYS: u32 = 32;

impl State {
    /// Starts `xwayland-satellite`, or what `SYSDECK_WM_XWAYLAND` names; an empty name is no X.
    /// Programs started afterwards are told its display.
    pub fn start_xwayland(&mut self) {
        let program = env::var_os("SYSDECK_WM_XWAYLAND").unwrap_or_else(|| PROGRAM.into());
        if program.is_empty() {
            return;
        }
        let taken = |number: u32| {
            Path::new(&format!("/tmp/.X11-unix/X{number}")).exists()
                || Path::new(&format!("/tmp/.X{number}-lock")).exists()
        };
        let Some(display) = free_display(taken) else {
            eprintln!("sysdeck-wm: no free X display");
            return;
        };
        let mut command = self.command(&program);
        command.arg(&display);
        match self.run_command(command) {
            Ok(()) => self.x_display = Some(OsString::from(display)),
            Err(error) => eprintln!(
                "sysdeck-wm: X programs will not run, no {}: {error}",
                program.to_string_lossy()
            ),
        }
    }
}

fn free_display(taken: impl Fn(u32) -> bool) -> Option<String> {
    (0..=DISPLAYS)
        .find(|number| !taken(*number))
        .map(|number| format!(":{number}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_display_nobody_has_is_taken() {
        assert_eq!(free_display(|_| false), Some(":0".to_owned()));
        assert_eq!(free_display(|n| n < 2), Some(":2".to_owned()));
        assert_eq!(free_display(|n| n < DISPLAYS), Some(":32".to_owned()));
        assert_eq!(free_display(|_| true), None);
    }
}
