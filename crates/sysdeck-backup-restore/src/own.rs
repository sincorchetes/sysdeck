//! What a class that hands a restore to a person needs besides the writer: to make a folder with a
//! mode of its own, to move a folder to another one **without replacing anything**, to give a tree to
//! somebody from the leaves up (`CAP_CHOWN` and nothing else), and to say that a folder is in use.

use rustix::fs::{
    AtFlags, FlockOperation, Gid, Mode, RenameFlags, Uid, chownat, flock, mkdirat, renameat_with,
};
use rustix::io::Errno;

use crate::{
    dir::{Dir, io, single},
    error::RestoreError,
};

/// A tree is never deeper than the restore that made it could make; this is a stop for a folder that
/// somebody else made.
const DEEPEST: usize = 256;

impl Dir {
    /// Makes the folder `name` with exactly `mode` and opens it; one that is there is `Duplicate`. The
    /// mode is set once the folder is made, so that the `umask` of the process (which a unit sets to
    /// `0077`) does not take from it what it was asked to have.
    pub fn make_dir_with(&self, name: &str, mode: u32) -> Result<Self, RestoreError> {
        single(name)?;
        match mkdirat(&self.0, name, Mode::from_raw_mode(0o700)) {
            Ok(()) => {
                let made = self.child(name)?;
                made.set_mode(mode)?;
                Ok(made)
            }
            Err(Errno::EXIST) => Err(RestoreError::Duplicate),
            Err(_) => Err(RestoreError::Io),
        }
    }

    /// Moves `from` of this folder to `to` of `other`, **replacing nothing**: a name that is taken is
    /// `Duplicate`.
    pub fn rename_into(&self, from: &str, other: &Self, to: &str) -> Result<(), RestoreError> {
        single(from)?;
        single(to)?;
        match renameat_with(&self.0, from, &other.0, to, RenameFlags::NOREPLACE) {
            Ok(()) => Ok(()),
            Err(Errno::EXIST) => Err(RestoreError::Duplicate),
            Err(_) => Err(RestoreError::Io),
        }
    }

    /// Gives the entry `name` of this folder to `uid` and `gid`; a link is given and never followed.
    pub fn give(&self, name: &str, uid: u32, gid: u32) -> Result<(), RestoreError> {
        single(name)?;
        chownat(
            &self.0,
            name,
            Some(Uid::from_raw(uid)),
            Some(Gid::from_raw(gid)),
            AtFlags::SYMLINK_NOFOLLOW,
        )
        .map_err(io)
    }

    /// Says that this folder is in use, for as long as the descriptor is open: whoever asks for it
    /// alone while it is shared is told no. The system lets go of it when the process ends, **a kill
    /// included**.
    pub fn hold_shared(&self) -> Result<(), RestoreError> {
        flock(&self.0, FlockOperation::LockShared).map_err(io)
    }

    /// Takes this folder for itself if nobody is using it; `false` if somebody is. Nothing waits.
    pub fn take_alone(&self) -> Result<bool, RestoreError> {
        match flock(&self.0, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Ok(true),
            Err(Errno::WOULDBLOCK) => Ok(false),
            Err(_) => Err(RestoreError::Io),
        }
    }

    /// Lets go of what `hold_shared` or `take_alone` took.
    pub fn let_go(&self) -> Result<(), RestoreError> {
        flock(&self.0, FlockOperation::Unlock).map_err(io)
    }
}

/// Gives everything **inside** `dir` to `uid` and `gid`, **from the leaves up**: a folder is given
/// only after everything in it, so that the process, which can enter only what is its own, never
/// loses the way into what it has still to give. A link is given and never followed. `dir` itself is
/// not given; the caller does it last.
pub fn hand_over(dir: &Dir, uid: u32, gid: u32) -> Result<(), RestoreError> {
    inside(dir, uid, gid, 0)
}

fn inside(dir: &Dir, uid: u32, gid: u32, depth: usize) -> Result<(), RestoreError> {
    if depth > DEEPEST {
        return Err(RestoreError::TooDeep);
    }
    for (name, kind) in dir.names()? {
        let name = std::str::from_utf8(&name).map_err(|_| RestoreError::Io)?;
        if kind == rustix::fs::FileType::Directory {
            let deeper = depth.checked_add(1).ok_or(RestoreError::TooDeep)?;
            inside(&dir.child(name)?, uid, gid, deeper)?;
        }
        dir.give(name, uid, gid)?;
    }
    Ok(())
}
