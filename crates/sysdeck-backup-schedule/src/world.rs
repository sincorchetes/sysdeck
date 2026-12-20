//! What the calendar asks of the machine, as traits, so that it is tested without one.

use sysdeck_backup_snap::{CopyFailure, Source};
use sysdeck_backup_wire::Reach;

/// How a request for a run came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    /// The run ended well (and wrote its own record).
    Done,
    /// The run began and ended badly; it wrote its own record.
    Failed,
    /// The run began and the connection ended without a word of how: it may have been killed
    /// before it wrote anything, so the calendar writes the failure.
    Lost,
    /// Another run holds what this one needs: it did not begin.
    Busy,
    /// It did not begin: refused, failed, or nobody answered.
    NotBegun,
}

pub trait Destination {
    /// Is the repository there, is it another thing, or can the class not tell.
    fn reach(&mut self) -> Result<Reach, CopyFailure>;
}

pub trait Cycles {
    /// Asks for a run of the source (a volume or a dataset) and **waits for its end**.
    fn run(&mut self, source: &Source) -> Ran;
}
