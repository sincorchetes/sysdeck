//! What the options of a unit that need a user namespace give (a system and a home that cannot
//! be written), given by the service to itself with Landlock, which needs no namespace and so
//! leaves `/proc/<pid>/exe` of the other programs readable (see `sysdeck-owners`).
//!
//! Landlock confines the thread that asks and the threads it makes afterwards, so it is asked for
//! before the runtime starts.

#![forbid(unsafe_code)]

use std::path::Path;

use landlock::{
    ABI, Access, AccessFs, AccessNet, BitFlags, CompatLevel, Compatible, PathBeneath, PathFd,
    Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus, Scope,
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
    /// One file that is there: it can be written to and cut short (what a program that rewrites
    /// a file in place does), and nothing can be made, removed or put in its place. For a file that
    /// a folder cannot be given, such as `/etc/group`: the rest of `/etc` stays out of reach.
    File(&'a Path),
    /// A device file, or the folder of some (`/dev/dri`): they can be written and be given
    /// `ioctl`, which Landlock holds back from every device that is not named. Nothing can be
    /// made or removed there.
    Device(&'a Path),
    /// A socket by path, or a folder of them, that a program shut away by `isolate_places` may
    /// still connect to. It means nothing to `confine_places` (which holds no connection back), and
    /// nothing on a kernel that cannot hold sockets by path back (see
    /// `holds_back_path_sockets`): there it is left out, not an error.
    Socket(&'a Path),
}

impl Place<'_> {
    fn path(&self) -> &Path {
        match self {
            Place::Folder(path) | Place::File(path) | Place::Device(path) | Place::Socket(path) => {
                path
            }
        }
    }

    fn rights(&self) -> BitFlags<AccessFs> {
        match self {
            Place::Folder(_) => AccessFs::from_write(ABI_ASKED),
            Place::File(_) => AccessFs::WriteFile | AccessFs::Truncate,
            Place::Device(_) => AccessFs::WriteFile | AccessFs::IoctlDev,
            Place::Socket(_) => AccessFs::ResolveUnix.into(),
        }
    }
}

/// Whether this kernel can hold back the connections to sockets by path (Landlock 9,
/// `LANDLOCK_ACCESS_FS_RESOLVE_UNIX`, Linux 7.3). It is asked of the kernel by making a ruleset
/// that needs it and dropping it: nothing is confined.
pub fn holds_back_path_sockets() -> bool {
    Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::ResolveUnix)
        .and_then(Ruleset::create)
        .is_ok()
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
///   user): its own children are inside;
/// - **on a kernel that has Landlock 9** (Linux 7.3), it can connect to no socket by path, such as
///   the bus of the session (`/run/user/<uid>/bus`), but those under a `Place::Socket`. On an
///   older kernel those connections are **not** held back and nothing says so in the result (it is
///   still `Fully`, the kernel having no right to give): `holds_back_path_sockets` tells it.
pub fn isolate_places(places: &[Place<'_>]) -> Result<Confined, Failed> {
    confine_with(places, true)
}

fn confine_with(places: &[Place<'_>], isolated: bool) -> Result<Confined, Failed> {
    let path_sockets = isolated && holds_back_path_sockets();
    let mut asked = Ruleset::default().handle_access(AccessFs::from_write(ABI_ASKED))?;
    if isolated {
        asked = asked
            .handle_access(AccessNet::from_all(ABI_ISOLATED))?
            .scope(Scope::from_all(ABI_ISOLATED))?;
    }
    if path_sockets {
        asked = asked.handle_access(AccessFs::ResolveUnix)?;
    }
    let mut ruleset = asked.create()?;
    for place in places {
        if matches!(place, Place::Socket(_)) && !path_sockets {
            continue;
        }
        let path = PathFd::new(place.path())?;
        ruleset = ruleset.add_rule(PathBeneath::new(path, place.rights()))?;
    }
    Ok(match ruleset.restrict_self()?.ruleset {
        RulesetStatus::FullyEnforced => Confined::Fully,
        RulesetStatus::PartiallyEnforced => Confined::Partly,
        RulesetStatus::NotEnforced => Confined::Not,
    })
}

/// Confines as `confine` does and gives the line for the journal. A kernel with no Landlock is
/// said in the line and is not an error; anything else that keeps the process from being confined
/// is one, with the same words: a service that asks to be confined does not run without it.
pub fn confine_or_stop(folder: Option<&Path>) -> Result<String, Failed> {
    let result = confine(folder);
    let line = say(&result, folder.is_some());
    match result {
        Ok(_) => Ok(line),
        Err(_) => Err(line.into()),
    }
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

#[cfg(test)]
mod sockets_tests;
