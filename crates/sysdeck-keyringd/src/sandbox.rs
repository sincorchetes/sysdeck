//! What the options of the unit that need a user namespace used to give (a system and a home that
//! cannot be written), given by the service to itself with Landlock, which needs no namespace and
//! so leaves `/proc/<pid>/exe` of the other programs readable (see `owners`).
//!
//! Landlock confines the thread that asks and the threads it makes afterwards, so it is asked for
//! before the runtime starts.

use std::path::Path;

use landlock::{
    ABI, AccessFs, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
};

/// The newest version of Landlock whose rights are asked for; an older kernel gives what it has.
const ABI_ASKED: ABI = ABI::V5;

/// Why it could not be done: the folder, or the kernel.
pub type Failed = Box<dyn std::error::Error>;

/// How far the kernel confined the process.
#[derive(Debug, PartialEq, Eq)]
pub enum Confined {
    /// Every right that was asked for is held back.
    Fully,
    /// The kernel knows fewer rights than were asked for: what it knows is held back.
    Partly,
    /// The kernel has no Landlock, or it is off: nothing is held back.
    Not,
}

/// From now on this process and its threads can change no file but those under `folder`. Reading,
/// the sockets and the pipes that are open are not touched.
pub fn confine(folder: &Path) -> Result<Confined, Failed> {
    let writes = AccessFs::from_write(ABI_ASKED);
    let status = Ruleset::default()
        .handle_access(writes)?
        .create()?
        .add_rule(PathBeneath::new(PathFd::new(folder)?, writes))?
        .restrict_self()?;
    Ok(match status.ruleset {
        RulesetStatus::FullyEnforced => Confined::Fully,
        RulesetStatus::PartiallyEnforced => Confined::Partly,
        RulesetStatus::NotEnforced => Confined::Not,
    })
}

/// The line for the journal about how it went.
pub fn say(result: &Result<Confined, Failed>) -> String {
    match result {
        Ok(Confined::Fully) => "it can write only in the folder of the vault".into(),
        Ok(Confined::Partly) => {
            "it can write only in the folder of the vault, as far as this kernel's Landlock goes"
                .into()
        }
        Ok(Confined::Not) => {
            "this kernel has no Landlock: nothing keeps it from writing elsewhere".into()
        }
        Err(error) => format!("it could not confine itself ({error})"),
    }
}

#[cfg(test)]
mod tests;
