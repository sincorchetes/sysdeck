//! What is told of HDR to the programs that ask (`sysdeck-wm --hdr-status`, the Display panel): one
//! line for each monitor in the file of the session (`sysdeck_monitors::hdr`). Asked for off, nothing
//! is written, and the lack of the file is what says so.

use std::io;

use sysdeck_monitors::Folders;
use sysdeck_monitors::hdr::{self, Monitor, Reason, Status};

use super::state::{State, Why};
use crate::color_policy::Mode;

/// How a monitor in this state is told. `Trying` lasts no longer than one call and is never what is
/// left, so it is told as what the monitor still is.
pub fn status_of(state: State) -> Status {
    match state {
        State::Sdr | State::Trying => Status::Sdr,
        State::Hdr => Status::Hdr,
        State::Refused(Why::TestFailed) => Status::Refused(Reason::Test),
        State::Refused(Why::ModesetFailed) => Status::Refused(Reason::Modeset),
    }
}

/// The monitors, with their names, as the file says them.
pub fn monitors_of(monitors: impl IntoIterator<Item = (String, State)>) -> Vec<Monitor> {
    monitors
        .into_iter()
        .map(|(name, state)| Monitor {
            name,
            status: status_of(state),
        })
        .collect()
}

/// Writes the file, if HDR was asked for.
pub fn tell(folders: &Folders, mode: Mode, monitors: &[Monitor]) -> io::Result<()> {
    match mode {
        Mode::Off => Ok(()),
        Mode::On => hdr::set(folders, monitors),
    }
}

#[cfg(test)]
mod tests;
