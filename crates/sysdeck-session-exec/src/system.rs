//! What this program asks of the machine, as a trait, so that [`crate::run`] can be tested with a
//! machine that fakes it. Dropping privileges for real needs root: that is for the virtual
//! machine, and [`crate::os::Os`] is what it runs.

use std::{
    io,
    os::fd::OwnedFd,
    path::{Path, PathBuf},
};

use crate::Request;

/// The user who logs in, as the databases of the system say (through NSS: files, sssd, LDAP).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub uid: u32,
    pub gid: u32,
    /// Every group, the primary one included: what `initgroups` would set.
    pub groups: Vec<u32>,
    pub home: PathBuf,
}

/// The real, effective and saved ids of a process. All three matter: a saved id that is still root
/// lets the process go back to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ids {
    pub real: u32,
    pub effective: u32,
    pub saved: u32,
}

impl Ids {
    pub const fn all(id: u32) -> Self {
        Self {
            real: id,
            effective: id,
            saved: id,
        }
    }
}

pub trait System {
    fn effective_uid(&self) -> u32;
    /// The numbers of the open descriptors, without the one that is used to list them.
    fn open_descriptors(&self) -> io::Result<Vec<i32>>;
    /// The numbers of the open descriptors above 2 that are **not** closed on `exec`: they would
    /// be in the session.
    fn inherited_descriptors(&self) -> io::Result<Vec<i32>>;
    fn account(&mut self, name: &str) -> io::Result<Option<Account>>;
    /// The process that started this one.
    fn parent(&mut self) -> u32;

    fn set_groups(&mut self, groups: &[u32]) -> io::Result<()>;
    /// Sets the real, effective and saved group id.
    fn set_gid(&mut self, gid: u32) -> io::Result<()>;
    /// Sets the real, effective and saved user id.
    fn set_uid(&mut self, uid: u32) -> io::Result<()>;
    fn uids(&mut self) -> io::Result<Ids>;
    fn gids(&mut self) -> io::Result<Ids>;
    fn groups(&mut self) -> io::Result<Vec<u32>>;
    /// Tries to become root again, in every way there is, and says whether any worked.
    fn can_become_root_again(&mut self) -> bool;

    /// Asks for a `SIGTERM` when the process that started this one dies.
    fn die_with_parent(&mut self) -> io::Result<()>;
    fn new_session(&mut self) -> io::Result<()>;
    fn change_directory(&mut self, path: &Path) -> io::Result<()>;
    /// A stream of the journal for the lines of `identifier`, as whoever this process is by now.
    fn journal_stream(&mut self, identifier: &str) -> io::Result<OwnedFd>;
    /// Replaces this process with the session, which writes to `output` and nowhere else. It
    /// only returns, with the reason, if it could not.
    fn exec(&mut self, request: &Request, output: OwnedFd) -> io::Error;
}
