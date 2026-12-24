//! What the options of a unit that need a user namespace give (a system and a home that cannot
//! be written), given by the service to itself with Landlock, which needs no namespace and so
//! leaves `/proc/<pid>/exe` of the other programs readable (see `sysdeck-owners`).
//!
//! Landlock confines the thread that asks and the threads it makes afterwards, so it is asked for
//! before the runtime starts.

#![forbid(unsafe_code)]

use std::path::Path;

use landlock::{
    ABI, Access, AccessFs, AccessNet, BitFlags, PathBeneath, PathFd, Ruleset, RulesetAttr,
    RulesetCreatedAttr, RulesetStatus, Scope,
};

/// The newest version of Landlock whose rights are asked for; an older kernel gives what it has.
const ABI_ASKED: ABI = ABI::V5;

/// The version of Landlock that has what `isolate_places` asks for on top: TCP (4) and the scopes
/// of the abstract sockets and the signals (6). An older kernel gives what it has.
const ABI_ISOLATED: ABI = ABI::V6;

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
    confine_with(places, false)
}

/// The same, and also cut off from what is outside it, for a program that is not trusted with it:
///
/// - no TCP socket can be bound or connected (there is no port it may use);
/// - it cannot connect to a socket of the abstract namespace that a process outside it made
///   (sockets made inside are free, and so is being connected to);
/// - it cannot send a signal to a process outside it (or be one that kills the programs of the
///   user): its own children are inside.
///
/// **What it does not hold back:** sockets by path, such as the bus of the session
/// (`/run/user/<uid>/bus`). Landlock can only do that from its version 9
/// (`LANDLOCK_ACCESS_FS_RESOLVE_UNIX`, Linux 7), which a kernel 6.18 does not have. The step that
/// follows, once there is a kernel to try it on, is to ask for that right and name the sockets
/// that the program needs (the one of the compositor, the ones of its own folder, `/dev/log` and
/// the socket of `nscd`: what the trace of `xwayland-confine.md` found), here, in `confine_with`.
pub fn isolate_places(places: &[Place<'_>]) -> Result<Confined, Failed> {
    confine_with(places, true)
}

fn confine_with(places: &[Place<'_>], isolated: bool) -> Result<Confined, Failed> {
    let mut asked = Ruleset::default().handle_access(AccessFs::from_write(ABI_ASKED))?;
    if isolated {
        asked = asked
            .handle_access(AccessNet::from_all(ABI_ISOLATED))?
            .scope(Scope::from_all(ABI_ISOLATED))?;
    }
    let mut ruleset = asked.create()?;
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

#[cfg(test)]
mod isolation_tests;
