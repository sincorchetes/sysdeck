//! What the options of a unit that need a user namespace give (a system and a home that cannot
//! be written), given by the service to itself with Landlock, which needs no namespace and so
//! leaves `/proc/<pid>/exe` of the other programs readable (see `sysdeck-owners`).
//!
//! Landlock confines the thread that asks and the threads it makes afterwards, so it is asked for
//! before the runtime starts.

#![forbid(unsafe_code)]

use std::path::Path;

use landlock::{
    ABI, AccessFs, BitFlags, PathBeneath, PathFd, Ruleset, RulesetAttr, RulesetCreatedAttr,
    RulesetStatus,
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

/// A place that a confined process may still write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place<'a> {
    /// A folder: files in it and under it can be made, written and removed.
    Folder(&'a Path),
    /// A device file, or the folder of some (`/dev/dri`): they can be written and be given
    /// `ioctl`, which Landlock holds back from every device that is not named. Nothing can be
    /// made or removed there.
    Device(&'a Path),
}

impl Place<'_> {
    fn path(&self) -> &Path {
        match self {
            Place::Folder(path) | Place::Device(path) => path,
        }
    }

    fn rights(&self) -> BitFlags<AccessFs> {
        match self {
            Place::Folder(_) => AccessFs::from_write(ABI_ASKED),
            Place::Device(_) => AccessFs::WriteFile | AccessFs::IoctlDev,
        }
    }
}

/// From now on this process and its threads can change no file but those under `folder`, or none
/// at all if there is no folder. Reading, the sockets and the pipes that are open are not touched.
pub fn confine(folder: Option<&Path>) -> Result<Confined, Failed> {
    match folder {
        Some(folder) => confine_places(&[Place::Folder(folder)]),
        None => confine_places(&[]),
    }
}

/// The same for several places. One that is not there is an error and nothing is confined: the
/// caller leaves out the devices that its machine does not have.
pub fn confine_places(places: &[Place<'_>]) -> Result<Confined, Failed> {
    let mut ruleset = Ruleset::default()
        .handle_access(AccessFs::from_write(ABI_ASKED))?
        .create()?;
    for place in places {
        let path = PathFd::new(place.path())?;
        ruleset = ruleset.add_rule(PathBeneath::new(path, place.rights()))?;
    }
    Ok(match ruleset.restrict_self()?.ruleset {
        RulesetStatus::FullyEnforced => Confined::Fully,
        RulesetStatus::PartiallyEnforced => Confined::Partly,
        RulesetStatus::NotEnforced => Confined::Not,
    })
}

/// The line for the journal about how it went; `folder` is whether it was left a place to write.
pub fn say(result: &Result<Confined, Failed>, folder: bool) -> String {
    let allowed = if folder {
        "it can write only in its own folder"
    } else {
        "it can write nowhere"
    };
    say_allowed(result, allowed)
}

/// The same line with `allowed` as the words for what is left writable.
pub fn say_allowed(result: &Result<Confined, Failed>, allowed: &str) -> String {
    match result {
        Ok(Confined::Fully) => allowed.into(),
        Ok(Confined::Partly) => format!("{allowed}, as far as this kernel's Landlock goes"),
        Ok(Confined::Not) => {
            "this kernel has no Landlock: nothing keeps it from writing elsewhere".into()
        }
        Err(error) => format!("it could not confine itself ({error})"),
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod places_tests;
