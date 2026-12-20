//! The moments of a restore at which something has just become true on the disk. A test stops the
//! process at each of them to see what a kill would leave.

use crate::report::Report;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Everything is checked and the room is there; nothing is written yet.
    Planned,
    /// A folder was made, `0700`.
    DirMade,
    /// A file with a temporary name was made, empty, `0600`.
    StagingCreated,
    /// The whole content is in it, and verified.
    ContentWritten,
    /// Its mode (without the special bits) and its time are set.
    ModeSet,
    /// It has its name, moved there without replacing anything.
    Renamed,
    /// A link was made.
    LinkMade,
    /// A folder has all its entries, and its mode and its time.
    DirFinalized,
}

pub trait Observer {
    fn at(&mut self, step: Step);

    /// What has been written so far, told after each file is whole and has its name.
    fn progress(&mut self, _so_far: &Report) {}
}

/// Nobody is watching.
impl Observer for () {
    fn at(&mut self, _: Step) {}
}
