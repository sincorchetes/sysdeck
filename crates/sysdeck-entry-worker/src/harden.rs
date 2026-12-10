//! What the worker does to itself before it reads the first answer (decision D3 of
//! `docs/design/pam-binding.md`): nothing may copy its memory out of root's hands. It fails
//! closed: if one step fails no password is handled.

use std::io;

use rustix::{
    mm::{MlockAllFlags, mlockall},
    process::{DumpableBehavior, Resource, Rlimit, getrlimit, set_dumpable_behavior, setrlimit},
};

pub trait Process {
    fn core_limit(&self) -> Rlimit;
    fn set_core_limit(&mut self, limit: Rlimit) -> io::Result<()>;
    /// No core dumps of this process and no tracing by others. A program it runs starts without
    /// this, as any program does.
    fn forbid_dumps(&mut self) -> io::Result<()>;
    /// Keeps all the memory, present and future, out of swap.
    fn lock_memory(&mut self) -> io::Result<()>;
}

/// The core limit the process started with, which the session of the user must get back: a limit
/// is inherited by what a process runs, and dumps of their programs are theirs to decide.
#[derive(Debug)]
pub struct CoreLimit(Rlimit);

impl CoreLimit {
    /// The process stays not dumpable: this is for what it runs.
    pub fn restore(self, process: &mut impl Process) -> io::Result<()> {
        process.set_core_limit(self.0)
    }
}

pub fn harden(process: &mut impl Process) -> io::Result<CoreLimit> {
    process.forbid_dumps()?;
    let before = process.core_limit();
    // Only the soft limit, so that it can be put back.
    process.set_core_limit(Rlimit {
        current: Some(0),
        maximum: before.maximum,
    })?;
    process.lock_memory()?;
    Ok(CoreLimit(before))
}

pub struct ThisProcess;

impl Process for ThisProcess {
    fn core_limit(&self) -> Rlimit {
        getrlimit(Resource::Core)
    }

    fn set_core_limit(&mut self, limit: Rlimit) -> io::Result<()> {
        Ok(setrlimit(Resource::Core, limit)?)
    }

    fn forbid_dumps(&mut self) -> io::Result<()> {
        Ok(set_dumpable_behavior(DumpableBehavior::NotDumpable)?)
    }

    fn lock_memory(&mut self) -> io::Result<()> {
        Ok(mlockall(MlockAllFlags::CURRENT | MlockAllFlags::FUTURE)?)
    }
}

#[cfg(test)]
mod tests;
