//! The guests of libvirt, frozen around the one call that must see them still: the client of the unit
//! `sysdeck-backup-guest-run` and what a run does with its answers. The unit does the freezing and
//! decides, machine by machine, what the policy of each says (`docs/design/backups.md`); this side
//! only asks, waits, and **thaws on every way out**.
//!
//! The layers know nothing of the kind of volume: LVM, ZFS and Btrfs each wrap their own call that
//! makes the snapshot with a [`Freezer`].

mod decorator;
mod profile;
mod socket;

#[cfg(test)]
pub(crate) mod fakes;

use sysdeck_backup_guest::{Refusal, Why};
use sysdeck_backup_snap::{RunId, Source};
use sysdeck_libvirt::DomainUuid;

pub use decorator::Quiesced;
pub use profile::{Need, need};
pub use socket::SocketFreezer;

/// The machines are as the profile wants them: take the snapshot.
#[derive(Debug)]
pub enum Froze {
    /// There is nothing to freeze for this volume. The unit closed the connection.
    Nothing,
    /// `frozen` machines are frozen, and **stay so only while this lives and for 30 s at the most**.
    /// A hold that is dropped without being thawed closes the connection, and the unit thaws.
    Ready { frozen: usize, hold: Box<dyn Hold> },
}

/// Why the snapshot must **not** be taken. Nothing is left frozen in any of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The unit says which machines stop the run, and why.
    Abort(Vec<(DomainUuid, Why)>),
    /// Another process holds the run: it cannot be.
    Busy,
    /// Libvirt could not say what the machines are (decision R: the run stops).
    Unavailable,
    /// The unit turned the request away: a rule that is wrong, not a machine.
    Refused(Refusal),
    /// There is no unit to talk to, or it went, or it did not answer in time.
    Unreachable,
    /// The unit said something that is not an answer to a freeze.
    Garbled,
}

impl Stop {
    /// Said for the journal of the system: words and counts, never a name from the system.
    pub fn words(&self) -> String {
        match self {
            Self::Abort(machines) => format!("the run stops ({} machines)", machines.len()),
            Self::Busy => "the unit is busy".to_owned(),
            Self::Unavailable => "libvirt does not answer".to_owned(),
            Self::Refused(code) => format!("the unit refused ({})", code.word()),
            Self::Unreachable => "the unit is not there".to_owned(),
            Self::Garbled => "the unit said what it should not".to_owned(),
        }
    }
}

/// How the thaw ended, as the unit says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thawed {
    /// Thawed in time: the snapshot was taken inside the window.
    Thawed,
    /// That many machines could not be thawed: somebody has to look.
    ThawFailed(usize),
    /// The watchdog thawed before it was asked: the snapshot may have been taken **after** it.
    Deadline,
    /// No answer, a broken one, or the end of the connection: nothing can be said of the snapshot.
    Lost,
}

/// Asks the unit to freeze the machines of the profile for one volume.
pub trait Freezer {
    fn freeze(&mut self, run: RunId, source: &Source) -> Result<Froze, Stop>;
}

/// What is held while the machines are frozen.
pub trait Hold: std::fmt::Debug {
    /// Asks for the thaw and says how it went. A hold that is not thawed and is dropped is the same as
    /// the end of the connection, which the unit thaws on its own.
    fn thaw(self: Box<Self>) -> Thawed;
}

#[cfg(test)]
mod tests;
